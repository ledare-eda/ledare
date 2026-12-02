<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: `ledare_block` and `ledare_variant` are symbolic macros, on a block API of files and targets

Status: implemented on 2026-12-02, step 9 the last; proposed on 2026-12-02, from
a design discussion with the user, whose decisions are recorded in
[The user's decisions](#the-users-decisions).
[What was measured](#what-was-measured) reports probes in a throwaway workspace
on Bazel 9.3.3, which isn't kept, and a `bazel query` of this repository at main
`435a57e5c`; the rest is from reading the code. Nothing is built. Revised the
same day after an independent review, which corrected counts and inventories,
split the block's data file into its generator and its description, made what
`ledare_values` writes for a variant an overlay with a file's semantics, had a
target's facts name the exceptions that it reads, said how the planned estimates
reach the answers' compile, added the calls and the string labels that the port
must still change, and put both macros into one last step. Revised again after a
second review, which kept each reader's own extraction of a shared exceptions
file, had the block's rule write its generator file, so that a block that isn't
finished has one, gave generators the identity that the generated modules have,
and recorded three more of the user's decisions. A third review added what
reaches a generator's children's files and the other blocks', the specs that
`ledare/signoff/fixture_specs` makes without a block, and that a verification's
two sets of Python stay apart. A fourth said what a generator file embeds, and
kept the exposed fields' rule to parameters. A fifth gave `ledare_values` a
variant's kind, every stated visibility the calling package, and a hand-written
alias of a block's companion a grant to Ledare. A sixth gave every target an
extraction and an answers' compile, so that no path depends on whether a block
has exceptions, and had step 2 hold every built file equal. The proposal merged
then, on the user's decision and with no review's approval; a seventh review,
which finished after, had `ledare_values` check what a variant states. Step 1,
the generator file, the description and their loader, landed on 2026-12-02, with
its decisions in blocks.md ("A block's schematic is a file: ..." and "A test or
a tool reads a block's parameters, requirements and generator from its
description, ..."), schematics.md ("Python reads a block's generator from its
generator file, ...", which replaced "Python imports the generator of a
schematic file from a module that the build writes") and decisions.md ("Tests
and tools read built parameters and requirements, and a block's generator,
through the block's description"). It settled [Open questions](#open-questions),
9 and 10: the files are `name_generator.binpb` and `name_description.binpb`, a
target's `name_description` the library that a test depends on; and the readers
were found by their imports, by name and in strings. It departed from the design
in two ways: a generator file holds its children's generators, in a flat table
of the block's and every one that it places, each once, not their files' paths,
so that a program reads one file and resolves no path in two trees, while an
edit of a child's schematic reruns the same actions as the paths would; and the
framework's programs and the drawers still take "module:function" for a
generator that Python makes, which Ledare's own tests of them name and no block
has. After step 1, the generator file and identity writer was ported from Python
to a single Rust binary (`ledare/schematic/procedural/generator_file.rs`) and
the record replaced its Python module and class fields with the defining
`.proto` path (`parameters_proto`) beside `parameters_message`, keeping the
record language-neutral while `ledare/block.py` derives Python's `_pb2` module
and class itself. Step 3, which frees the word, landed on 2026-12-02:
`decisions/verification.md` is `decisions/signoff.md`,
`ledare/signoff/verification.proto` is `reports.proto`, and the PDKs' tools'
libraries are `//ledare/pdk:<pdk>_physical_verification`.
[Open questions](#open-questions) lists what was not verified. Step 5,
`ledare_exceptions`, landed on 2026-12-02, with its decision in signoff.md ("A
check's accepted shortfalls and opt-outs live in the target's exceptions file;
..."), summarized in decisions.md, and blocks.md's "A variant is made from its
block's target: ..." changed for it. It settled
[Open questions](#open-questions), 6: the validator reads of the other readers
only their processes and whether they have a layout and a spec, which the facts
carry. `ledare_exceptions` is a symbolic macro, so each facts target is visible
to `//ledare`, which names it by a label that it derives. Step 6, "Transient
figures into the exceptions file", landed on 2026-12-02: `transient_figure`
entries live in `ledare/exceptions.proto` and are validated and extracted per
process by `ledare/exceptions/`, `transient_figures` is gone from
`ledare_block`, `ledare_variant`, `_block` and `LedareBlockInfo`,
`blocks/voltages.bzl` is deleted, and the decisions in `signoff.md` ("A block
may hold its devices' transients to a figure of its own, ...", "A check's
accepted shortfalls and opt-outs live in the target's exceptions file; ...", "A
switching block lists each node...", "The Voltages: transients row..."),
`decisions.md`, `blocks.md` and `specs.md` were updated for it. Step 2,
`ledare_values` and the fixtures' helpers, landed on 2026-12-02, with its
decisions in blocks.md ("A block's parameters and requirements are compiled to
deterministic binary protos by a two-stage native pipeline, from files, ..." and
the parameters view's) and schematics.md ("A variant states its parameters as
what differs from its block's, in files, ..."). Every target's built parameters
and requirements are the bytes that they were, all 553 that build, so no
variant's dict undid what its file or its block left, and no simulation reran.
It settled [Open questions](#open-questions), 1, 2, 3, 7 and 8: the merge
separates, the block's second stage filling in the children and checking the
whole; `ledare_values` writes a `.binpb`, which the view reads with the file and
the dict that it came from; `processes` names the processes on which a target
states no file, and none that a file names; no overlay states what it clears, as
none needed to; and the view names a value of the dict as the BUILD file's and
one of the file by its path, from `LedareValuesInfo`, so that its pages are the
bytes that they were. It departed from the design in three ways: the check of
what a variant states is `write_values`', on the params crate's public API, with
a test that holds it equal to the merge's own, because the sign-off planners and
the Python extension link that crate, and a change of it would rerun every
planning and readings action; a block's `ledare_values` may state `kind` too,
which its errors name; and the literal dicts under `blocks/`, the buffer's
second stage's and the divider's even chain's, became files, as no `.bzl`
constant composes them. Step 7, "Estimates into the exceptions file", landed on
2026-12-02: `estimate_decline` and `estimate_override` entries live in
`ledare/exceptions.proto`, which the extraction validates against `ESTIMATES`
(`check_estimates` and the argument helpers of `listing.bzl` are gone) and
splits, per process, into a `TakenEstimates` file of each kind that an action
reads (`ESTIMATE_KINDS`) and an `EstimateReasons` file of each reader of the
reasons (`ESTIMATE_REASON_READERS`); `declined_estimates` and
`estimate_overrides` are gone from `ledare_block`, `ledare_variant`, `_block`
and `LedareBlockInfo`, which carries `estimates` and `estimate_reasons` in their
place; every block and variant has an extraction, and compiles both of its
answers files from its planned file; the qualification table reads its reasons
from a rule's file of arguments; and the decisions in `blocks.md` ("A block
declines one of Ledare's estimates in its exceptions file ..."), `signoff.md`,
`pdks_and_tools.md`, `specs.md` and `decisions.md` were updated for it. One
departure: the files of reasons are one per process and reader, not one per
process, so that an edit of a reason reruns only the tests that read that
estimate. [Acceptance](#acceptance)'s test of the cache is a manual tool,
`//tools/estimates_cache:estimates_cache_check`
([Checking the cache of a block's estimates](../../internal/simulations.md#checking-the-cache-of-a-blocks-estimates)),
not a test of the suite, as it edits a block's files and builds in the output
base; on `rc_lowpass` every step ran what it allows and nothing else. Step 4,
`ledare_verification`, landed on 2026-12-02, with its decisions in specs.md ("A
block's bench and spec are a target of their own, its verification, ...", which
replaced "A block whose spec is data names its files in `ledare_block`'s `spec`,
...", and "A spec of data reaches only the actions that read it, ...") and
concepts.md's definition of the word. Every spec of data, hooks file and spec
report is the bytes that it was, under the verification's names; only the
actions that name their paths reran, and no simulation. It settled
[Open questions](#open-questions), 4 and 5: every fixture's descriptor set is
its verification's `deps` and the condition's, in their order, and
`ledare_verification` is a symbolic macro, whose `name` gives the block its spec
of data, its hooks and its two sets of Python, two targets, in one provider. It
departed from the design in three ways: a measurement type's `name_library`
grants `//ledare` its visibility now, which step 8 was to do, as the
verification names it by a label that it derives; the fixtures' `fixture_block`
takes `requirements_message` with `requirements`, as a BUILD file can't read the
verification's message; and the programs' flags and the Rust and Python names of
the messages keep "type", where renaming them would rerun every action of the
spec checks' and the parameters view's for a word. Step 8, "Visibility, goldens,
suites and what a symbolic macro refuses", landed on 2026-12-02, with its
decisions in blocks.md ("Internal framework targets default to
`//ledare:internal`, ...", which records every target's stated visibility and
still rejects the conversion until step 9, and "Generated checks have a tag per
check and aggregate suites ...") and layout_library.md ("A block's golden test
is opt-in via `layout_golden`, ..." and "One tool updates every golden file,
..."). Every rule that the two macros make states its visibility, and has the
one that it had, its stated list or its package's default, with its own package:
a query of every rule under `//...` before and after found none whose visibility
differs. Each block and variant declares `name_<check>_tests`, and each of
`//blocks`' 23 aggregates selects the tests that it did. `layout_golden` names a
file that exists, as each of the 163 that the tests name does; the goldens'
`glob`, `native.exports_files` and the `native.existing_rule` of the package
suites, `_merged_parameters` and `_check_exceptions` are gone. One visibility
moves, by the user's decision after the step's review
([The user's decisions](#the-users-decisions), 16): a block's layout file, which
the macro exported private, takes its package's default, as its other files do
(21 under `blocks/`). The review also had the golden test's arguments refuse a
golden file other than the source file that `--update` writes. Step 9, the
macros, landed on 2026-12-02, and the proposal is implemented: `ledare_block`
and `ledare_variant` are `macro(...)`, each attribute typed and none
configurable, their docstrings the macros' `doc` and their attributes'. The
checks that read a label as the BUILD file's string take a `Label` and the
calling package, and write it in their messages as the BUILD file does
(`written` in `ledare/block_attributes.bzl`): `layout_problem`,
`schematic_problems`, `layout_golden_problem`, `_check_exceptions`,
`_schematic_of`, `_measurement_types_of`, the purity test's `$(rootpaths ...)`
and the paths from `layout` and `layout_golden`; the type checks that Bazel now
makes went, `children_problem` among them. Every rule under `//...` has the
visibility that it had, its stated list or its package's default with its own
package, but the two companion aliases of `ledare/tests/parameters_view_test`,
which grant `//ledare:__pkg__` theirs; each of the 32,550 rules that the macros
make is named `name` or `name_...`; each of `//blocks`' 23 aggregates selects
the tests that it did; and every action of `//...` was a cache hit, so every
built parameters, requirements, generator and description file is the bytes that
it was. `framework_tests/public_api` wraps both macros in a symbolic macro of
its own, `wrapped_block`. blocks.md's "Internal framework targets default to
`//ledare:internal`, ..." records the conversion, which it rejected until this
step. Two departures: an int attribute has no None, so a variant's
`simulation_stages` is 0 where it states none, which takes its block's, and a
block's `subcell_depth` is 1, whose check of a target without a diagram or a
script refuses another; and `layout` written `":x.stk"` names the file that
`"x.stk"` does, which the check of a string refused. The review of the step had
the macros' tools refuse what they would write of a block of another module's
repository, whose sources aren't in the workspace that `bazel run` runs in: its
stick edit and its golden test's `--update` are given its repository and refuse,
and its import guard names its layout by its label, the file's own short path
(`ledare/tests/other_repository_test`, on a block of a fixture repository); kept
a golden file's name free of a glob's `*`, `?` and `[`; and had the guide say
what a BUILD file written for the legacy macros changes: a process without a
file in `processes`, not a file dict's `None`.

## What

`ledare_block` and `ledare_variant` become Bazel symbolic macros, `macro(...)`,
with no legacy wrapper. To get there, what a block's BUILD file states changes:

- **A block's bench and spec are a target of their own, its verification.**
  `ledare_verification` replaces `spec_of_data(...)`, and the block names it:
  `verification = ":ota_verification"`.
- **A block's values are files.** `parameters_files` and `requirements_files`
  stay; the inline dicts `parameters` and `requirements` go. A separate macro,
  `ledare_values`, writes a file from a Starlark dict where values are shared or
  composed.
- **What a target accepts or claims with a reason is in its exceptions file.**
  `transient_figures`, `estimate_overrides` and `declined_estimates` move there.
  A file that several targets read is a target, `ledare_exceptions`, which names
  its readers once.
- **The build writes no Python module for a block.** The generated schematic
  module, `<stem>.py`, and the parameters library, `name_parameters.py`, go. A
  data file per block and one loader replace both.
- **Protobuf's word for a message.** `parameters_type` becomes
  `parameters_message`, and `requirements_type` `requirements_message`.

A block then reads:

```python
ledare_verification(
    name = "inverter_verification",
    bench = "inverter.bench",
    spec = "inverter.spec",
    measurements = [
        "//ledare/spec/measurements/library:energy_per_cycle",
        "//ledare/spec/measurements/library:logic_transfer",
        "//ledare/spec/measurements/library:propagation_delay",
    ],
    parameters_message = "blocks.inverter.InverterParameters",
    requirements_message = "blocks.inverter.InverterRequirements",
    deps = [":inverter_proto"],
)

ledare_block(
    name = "inverter",
    schematic = "inverter.schi",
    layout = "inverter.stk",
    verification = ":inverter_verification",
    parameters_message = "blocks.inverter.InverterParameters",
    parameters_files = {
        "gf180mcuD": "parameters/gf180mcuD.txtpb",
        "sky130A": "parameters/sky130A.txtpb",
    },
    requirements_files = {
        "gf180mcuD": "requirements/gf180mcuD.txtpb",
        "sky130A": "requirements/sky130A.txtpb",
    },
    exceptions = "inverter_exceptions.txtpb",
    layout_golden = "inverter_layout_golden.txtpb",
    golden_spdx = "//tools/lint:apache_2_golden_spdx",
    deps = [
        ":inverter_py_pb2",
        "//ledare/quantity",
    ],
)
```

## Why

- **The macros' targets can't be hidden today.** A legacy macro's targets are
  declared in the calling package, so every framework target that the macros
  pass to a rule must be `//visibility:public`, and every target that they make
  is visible to its package. blocks.md records the conversion as rejected
  ("Internal framework targets default to `//ledare:internal`, ..."), for five
  blockers: `struct` arguments, `native.existing_rule`, `native.exports_files`,
  `native.glob` and package test suites whose names the block's doesn't prefix.
  This proposal removes each.
- **The blockers are API smells of their own.** A struct that a function returns
  into an attribute (`spec_of_data`), JSON-shaped dicts in BUILD files, a Python
  module that the build writes so that tests can import a schematic, and a rule
  that finds another block's target by looking the package over, are each harder
  to read than a file or a target.
- **Typed attributes.** Bazel checks a symbolic macro's attributes before its
  implementation runs, which replaces the hand-written type checks of
  `block_attributes.bzl`.
- **Macros that wrap them.** A symbolic macro can't call a legacy macro that
  looks the package over or registers a finalizer. `ledare_sweep`
  ([bazel_sweeps.md](../bazel_sweeps.md)) makes variants, so it needs the
  variant's implementation to be callable from a symbolic macro.
- **"Spec" names two things.** `spec_of_data(bench = ..., spec = ...)` calls the
  pair what one of its halves is called.

Lazy macro evaluation isn't available in Bazel 9.3.3, so the conversion buys no
loading time now.

## Scope

In scope: the two macros and what they take; `ledare_verification`,
`ledare_exceptions` and `ledare_values`; the per-block data file and its loader;
the decisions and guides that state the present API.

Out of scope:

- **`has_layout` on a variant stays.** A macro still can't read its block's
  provider when BUILD files load.
- **`unsimulated` and `unfinished` stay attributes.** They decide whether `name`
  is usable, which is chosen when BUILD files load.
- **`process` stays a `py_library`** of the module that states the die's
  gradients, now an attribute of `ledare_verification`. Making it data is
  [left for later](#left-for-later).
- **The qualification table keeps its name.**
- **`layout_golden_test`,** the standalone macro, changes only as far as its
  `glob` must go.
- **PDK packaging** ([pdk_packages.md](../pdk_packages.md)).

## Where the code stands

- **The macros.** `ledare_block` and `ledare_variant` are `def`s in
  `ledare/ledare.bzl`, about 1,230 and 310 lines, most of it docstring. Their
  helpers (`_block_checks`, `_layout_targets`, `_library`) are plain functions,
  which a symbolic macro's implementation can call unchanged.
- **Call sites.** 114 blocks in 41 BUILD files and 39 variants in 19: 21 blocks
  and 6 variants under `blocks/`, 2 blocks under `framework_tests/`, the rest
  fixtures under `ledare/tests/`.
- **Arguments without an attribute type.** `spec = spec_of_data(...)`, 103 uses,
  18 of them through a named constant, all under `blocks/`, of which two are
  each shared by two blocks (the voltage divider's and the double tail's);
  `parameters`, 74 blocks and 36 variants; `requirements`, 13 and 5;
  `transient_figures`, 4; `estimate_overrides`, 3;
  `simulations = simulation_schedule(...)`, 6. `ledare/signoff/fixture_specs`
  calls `spec_of_data` too, for twelve specs' data and hooks, with no block.
- **A spec's two sets of Python.** What imports a spec of data as a class, with
  the process library (`name_spec_deps`), reaches the programs that read the
  spec; the measurement types' libraries (`name_measurement_types`) reach the
  sweep and a variant's alone, and BUILD files name them (specs.md, "A spec of
  data reaches only the actions that read it, ...").
- **A variant's merge.** On each process the merger applies the variant's file
  over its block's built file, visiting only the fields that the file sets
  (`replace_into` in `ledare/params/merge.rs`), and then its dict
  (`with_values`). So a dict can empty a list that the block sets, and a file
  can't. `strongarm_four_tracks` sets an enum by its value's name in its dict; a
  rough search found no variant that empties a list.
- **Inline values.** Under `blocks/`, 11 targets build `requirements` from
  Starlark constants (`SAR_ADC`, the buffer's `_SHARED`), each beside a
  requirements file of its own, and pick and rename values:
  `"clock_period": SAR_ADC[process]["comparator_clock_period"]`. Under
  `ledare/tests/`, about 100 calls pass small dicts, 22 of them `{}` on each
  process, which only names the process.
- **The generated schematic module.** `<stem>_schematic_module` writes
  `<stem>.py`, a `ScriptGenerator` of the file's text, the parameters' class,
  the children's generators and the paths of the front end's and the finish's
  programs. The first block of a package that names a file makes it and a later
  one finds it with `native.existing_rule` (`shared_module_problems`); 15 files
  are shared by 33 blocks. Five framework programs take it as
  `--generator=module:function`: the children test, the matching origins, the
  spec's `dut`, the sweep and the generated module's own test. The drawers
  import it through a layout's reference (`schematic_generator` in
  `ledare/layout/drawers/diagram_drawer.py`), `dut.py` passes the reference to
  its determinism case, and the children test, the matching origins and the
  sweep compare generators by identity; a variant's generator is its block's.
  The parameters library imports it for the parameters' class, and 73
  hand-written Python files import one, all tests or `testonly` tools. No
  `ledare_block` passes a non-empty `srcs`.
- **A generator's identity.** A generator is its module's one object. So `ota`
  and `ota_low_offset`, on one file, share a generator, which the children
  test's case of a parent whose generator another block declares rests on
  (`ledare/children_test.py`), and a layout finds a child's cells by
  `id(generator)` and the parameters' bytes (`ledare/layout/child_cells.py`). A
  `framework_tests` specimen on another package's file has a module, and so a
  generator, of its own. `ledare/tests/schi_test` calls `generated_module`
  without a block.
- **A block that isn't finished.** Its `name` is a target that fails to build,
  and `name_library` returns its `LedareBlockInfo`, which its checks and its
  parameters library read.
- **The parameters library.** `name_parameters.py`, which 62 Python files import
  and about 100 BUILD labels name.
- **Tests that call the rules and read the provider themselves.**
  `rules_for_tests` gives the macros' private rules to tests under
  `ledare/tests/`, `ledare/sweep` and `framework_tests/private`, which call
  `_block` 13 times, `_block_parameters` 15 and `_exceptions_extract` 7, and set
  `exceptions`, `declined_estimates` and `estimate_overrides` on them.
  `block_info_test` holds a provider's fields, its `generator` and its estimates
  among them, and its schedule by `simulation_schedule(...)`, 54 times. BUILD
  files name `name_data_spec`, `name_hooks_spec` and `name_exceptions` by their
  labels.
- **Package-wide targets.** `_package_check_suites` declares 23
  `ledare_<check>_tests` suites once a package, which `//blocks:<check>_tests`
  aggregates, and `_register_exceptions_readers` registers a finalizer that
  gives each exceptions extraction every reader of its file. Both find what the
  package has with `native.existing_rule`.
- **Other calls and strings that a symbolic macro refuses.**
  `_merged_parameters` calls `native.existing_rule` for a name that the package
  has already, and `_check_exceptions` for a rule in a file's place, which the
  extraction's rule checks again; `ledare_block` calls `native.exports_files`;
  and the goldens call `native.glob`. Several helpers take a label as the string
  that a BUILD file wrote: `layout_problem`, `_schematic_of`,
  `_measurement_types_of`, `_label_texts`, and the purity test's
  `$(rootpaths ...)` of `srcs`.
- **Exceptions files.** The macros' calls name 50 files, 20 of them read by more
  than one target, five of those under `blocks/`. Most entries of a shared file
  apply to every reader: 25 of 26 of the StrongARM's, 19 of 30 of the double
  tail's. The extraction of a block named `strongarm` is `strongarm_exceptions`
  today.
- **Estimates reach simulations.** `estimate_arguments` puts
  `--declined-estimate=<name>` and `--estimate-override=<name>|<value>` on the
  command lines of the spec's pool and the symmetry inputs, each given only the
  estimates of its kind, and none its reason. The estimates that the pool's
  planning reads go another way: `_planned_answers` compiles a block's own
  answers file from `planned_estimate_arguments`, and forwards the PDK's shared
  file where the block takes none, which it chooses at analysis. An override's
  value is a number, or for an estimate of several figures a dict from a
  figure's name to a number. About a dozen rules read the two attributes.
  `transient_figures` reaches the voltage test, the sweep, the sign-off table
  and the manual action of the sign-off view's data, each through a file of
  arguments, and no simulation.
- **"Verification" today.** One decisions file,
  `docs/internal/decisions/verification.md`, which 166 citations name; one
  proto, `ledare/signoff/verification.proto` (`verification_proto`), which
  re-exports five checks' reports, DRC's, LVS's and the symmetry, matching and
  electromigration checks' (about 380 identifiers); the PDKs' tools' libraries,
  `//ledare/pdk:sky130A_verification` and `gf180mcuD_verification`; and three
  tests of `ledare/layout` named after them (`verification_pdk_files_test`,
  `verification_pdk_files_found_test`, `verification_imports_found_test`). The
  guides say "checks" and "sign-off".

## What was measured

Probes in a throwaway workspace on Bazel 9.3.3:

| Asked | Found |
| -- | -- |
| `native.existing_rule` in a symbolic macro | Refused: "can only be used while evaluating a BUILD file, a legacy macro, or a rule finalizer" |
| `native.glob` in a symbolic macro | Refused |
| A finalizer instantiated from a symbolic macro | Refused: only from a BUILD file, a legacy macro that one calls, or another finalizer |
| A target whose name the macro's doesn't prefix | Declared, but "violates macro naming rules and cannot be built" |
| A `test_suite` so named, declared by two instances | The second conflicts with the first |
| A `test_suite` with `tags` and no `tests`, named `name_...` | Runs every test of the package with the tag, other instances' too |
| `native.exports_files(..., visibility = private)` in a macro | The file stops being visible to its own package's BUILD targets |
| `native.exports_files` of a file that the macro's name doesn't prefix | The file can't be built |
| A target of the macro with no `visibility` | Not visible to the calling package's own targets |
| `native.package_default_visibility()` in a symbolic macro | Returns the package's default, with the calling package |
| The macro's `visibility` where the caller gives none | The package's default, with the calling package |
| A label that an attribute passes, private to the caller | Usable by the macro's targets |
| A label that the macro derives as a string | Checked from the macro's package, not the caller's |
| A private target of one instance, used by another instance of a macro of the same package, in another package | Visible |
| `package(default_testonly = True)` | Applies inside the macro |
| A nested dict as a rule's or a macro's attribute | Refused: no attribute type holds one |
| `json.encode(...)` in a BUILD file, into `attr.string` and `attr.string_dict` | Works |
| A legacy macro that calls a symbolic macro | Works |
| Positional arguments | Refused |

The independent review probed the same Bazel and added, which this revision
takes from it:

| Asked | Found |
| -- | -- |
| A symbolic macro's target that names a legacy macro's private target by a derived label | Refused, where the same label of a symbolic sibling's target is visible |
| A symbolic macro called from another: its `visibility`, and `native.package_default_visibility()` | The first grants the wrapper's package; the second still gives the BUILD file's package's default |
| An action whose input another action rewrites byte for byte | The first reruns; the second is a cache hit |
| A symbolic macro's target whose stated visibility lacks the calling package | Not visible to the calling package's own targets |
| A symbolic macro's target that names a private alias of the BUILD file by a derived label | Refused, where the alias that an attribute names is visible |

A `bazel query` of every rule that the two macros make, 29,697:

- **Names.** The only targets that their macro's name doesn't prefix are the 23
  package suites, `_ledare_exceptions_readers` and its sentinel, and
  `<stem>_schematic_module` and `<stem>_schematic_descriptors` where the stem
  isn't the block's name. Every other name and predeclared output conforms.
- **Visibility.** Of the 7,360 under `//blocks`, 3,600 take the package's
  default visibility, 3,374 state `//visibility:private` and 386 state another.
- **Hand-written labels.** BUILD files name about 40 kinds of generated target
  in their own package and 13 in another's.

## The design

### The verification

A block's verification is its bench and the spec that its measurements are held
to, with the measurement types that the bench instantiates:

```python
ledare_verification(
    name = "ota_low_offset_verification",
    bench = "ota.bench",
    spec = "ota_low_offset.spec",
    measurements = _MEASUREMENTS,
    parameters_message = "blocks.ota.OtaParameters",
    requirements_message = "blocks.ota.OtaLowOffsetRequirements",
    process = "//blocks:process",
    deps = [":ota_proto"],
)
```

- **A bench held to two specs is two verifications,** as the OTA's and the
  low-offset OTA's are. Blocks that share both name one label, as the voltage
  divider's two and the double tail's two do with a constant struct today.
- **It builds what `name_data_spec`, `name_hooks_spec`, `name_spec_deps` and
  `name_measurement_types` are today,** and the descriptor set that a block
  declares by hand as `<block>_format_descriptors`, from its `deps` and the
  measurement proto. Its `deps` name every proto that the bench and the spec
  read: the voltage divider's and the RC low-pass's sets hold
  `//ledare/pdk:pdk_proto` too. `framework_tests`' format tests name those sets
  by their labels, which move to the verification's.
- **It can't depend on the block that names it,** so it states
  `parameters_message` and its proto `deps` itself. The block's rule refuses a
  verification whose `parameters_message` isn't its own.
- **It keeps its two sets of Python apart,** as today: what imports the spec as
  a class, with the process library, for the programs that read the spec, and
  the measurement types' libraries, for the sweep and a variant's. A program
  that reads the spec gets no measurement's code. The block keeps
  `name_measurement_types`, which forwards its verification's, as a variant
  names its block's by a derived label and BUILD files name it.
- **It stands without a block.** The twelve specs of
  `ledare/signoff/fixture_specs` become verifications, whose data and hooks
  their tests read from them.
- **The values of the requirements stay the target's.** The verification carries
  the message; a block and each variant of it state their own files.
- **"Spec" keeps its narrow meaning.** The `.spec` file, a spec check (each run
  of a verification, before layout and after it, on a process) and the spec
  suites keep their names: `<name>_spec_tests` of each block and variant since
  step 8 ([Check suites](#check-suites)), and `//blocks:spec_tests`.

`simulations = simulation_schedule(stages = N)` becomes `simulation_stages = N`
on the block and the variant, an int; a variant that states none takes its
block's.

### The word

Unqualified, "verification" in IC design is checking a design against its
specification by simulation. Layout checking carries a qualifier or a name of
its own: physical verification is DRC and LVS, and sign-off is everything that a
design passes before tapeout. Ledare's present uses of the bare word are for the
second kind, so they are renamed before the target lands:

| Today | Becomes |
| -- | -- |
| `docs/internal/decisions/verification.md` | `docs/internal/decisions/signoff.md` |
| `ledare/signoff/verification.proto`, `verification_proto` | `ledare/signoff/reports.proto`, `reports_proto` |
| `//ledare/pdk:<pdk>_verification`, the PDK's DRC, LVS and extraction tools | `//ledare/pdk:<pdk>_physical_verification` |
| `ledare/layout`'s `verification_pdk_files_test`, `verification_pdk_files_found_test`, `verification_imports_found_test` | `physical_verification_...` |
| The README's "end-to-end verification" | "verification and sign-off" |

`verified.py`, `UnverifiedError` and `extract_verified` stay: an extraction that
LVS confirmed is verified in the plain sense. docs/concepts.md defines the term
once.

### Values

`ledare_block` and `ledare_variant` take files alone. `ledare_values`, a
symbolic macro of its own, writes one file a process from a dict, merged over a
file where one is given:

```python
ledare_values(
    name = "values_strongarm_requirements",
    message = "blocks.strongarm.StrongArmRequirements",
    deps = [":strongarm_proto"],
    files = {
        "gf180mcuD": "requirements/gf180mcuD.txtpb",
        "sky130A": "requirements/sky130A.txtpb",
    },
    values = {
        process: json.encode({
            "clock_period": SAR_ADC[process]["comparator_clock_period"],
            "load": SAR_ADC[process]["comparator_load"],
            "max_width": SAR_ADC[process]["column_width"],
        })
        for process in _PROCESSES
    },
)

ledare_block(
    name = "strongarm",
    requirements_files = {
        process: ":values_strongarm_requirements_" + process
        for process in _PROCESSES
    },
    ...
)
```

- **The dict is encoded at the call.** No rule's or symbolic macro's attribute
  holds a nested dict, so `values` is a dict from a process to
  `json.encode(...)` of its values. `SAR_ADC` and the other `.bzl` constants
  stay dicts.
- **For a block it writes the block's whole file.** It merges the dict over the
  file where one is given, by the message's descriptor, as `_block_parameters`
  merges it today (`with_values`), with errors that name the field's path: a key
  replaces the file's value, a list too, an empty list empties it, and a string
  names an enum's value. The block's file attributes already take a generated
  file.
- **For a variant it takes `block` and `kind`,** `"parameters"` or
  `"requirements"`, in place of `message` and `deps`. The block's provider has
  both messages and their descriptors, of which `kind` chooses, as it does for
  `_block_proto_binary` today. That makes no cycle: the variant depends on the
  block and on the file, and the file on the variant's block alone.
- **For a variant it writes an overlay,** the fields that the dict and the file
  set, which the variant's merge applies over its block's as it applies a
  variant's file today.
- **It checks what a variant states, not what the overlay holds.** The merger
  checks every field that a variant's file sets and every key of its dict today
  (`check_settable` in `ledare/params/merge.rs`): parameters outside the block's
  package may set only the fields that the block exposes, and none may set a
  field that a child fills in; requirements may set any, in any package, as
  `sized_wide` loosens its block's from another package today. A key can leave
  nothing in the overlay, as an empty list does, so checking the overlay would
  pass what is refused now. `ledare_values` makes both checks on the file and
  the dict before it joins them, from the block's provider and its own label.
- **One overlay can't say what two steps undo.** Today the merge applies a
  variant's file and then its dict, and a step can remove what the one before it
  left: a dict empties a list or a map that the block sets, which a file can't,
  as the file's merge visits only the fields that are set; and a dict that sets
  a `oneof` back to a member that the file switched away from finds that member
  empty, where one overlay merged over the block's finds the block's fields in
  it. A rough search found no variant that empties a list or a map; the `oneof`
  case wasn't searched for. Nor can an overlay set a field of implicit presence
  to its default, which isn't written, so the block's value would stay where
  today's dict replaces it; `write_values` refuses such a key of a variant's
  dict, naming the target, the process and the field's path, as no block's
  message has one.
- **So step 2 holds every built file equal.** It changes no value: each target's
  `name_<pdk>_parameters.binpb` and `name_<pdk>_requirements.binpb` is byte for
  byte what it was. A variant whose file differs needs an overlay that states
  what it clears, or its two steps kept apart
  ([Open questions](#open-questions)).
- **Its name isn't `<block>_...`,** which is the block's macro's prefix.
- **A target's processes.** With no dict whose keys name them, a target that
  states no file on a process states `processes = [...]`: a parent whose
  parameters are all its children's, and a variant that keeps a process as its
  block has it.

Fixtures keep their one line through a helper of their own, a legacy `def` in
`ledare/tests/`, beside `pdk_parameters_files`, which does the same for lengths
that a PDK gives:

```python
def fixture_block(name, parameters = {}, parameters_files = {}, parameters_message = None, deps = [], **kwargs):
    ledare_values(
        name = "values_" + name,
        message = parameters_message,
        deps = deps,
        files = parameters_files,
        values = {pdk: json.encode(v) for pdk, v in parameters.items()},
    )
    processes = list(parameters_files) + [pdk for pdk in parameters if pdk not in parameters_files]
    ledare_block(
        name = name,
        parameters_files = {pdk: ":values_%s_%s" % (name, pdk) for pdk in processes},
        parameters_message = parameters_message,
        deps = deps,
        **kwargs
    )
```

It is visible to `//ledare/tests/...` and `//framework_tests/...` alone, so that
the public API stays the symbolic macros and files.

### Exceptions

A file that one target reads is named as today,
`exceptions = "inverter_exceptions.txtpb"`. A file that several read is a target
that names them:

```python
ledare_exceptions(
    name = "strongarm_shared_exceptions",
    src = "strongarm_exceptions.txtpb",
    targets = [
        ":strongarm",
        ":strongarm_four_tracks",
    ],
)

ledare_block(name = "strongarm", exceptions = ":strongarm_shared_exceptions", ...)
ledare_variant(name = "strongarm_four_tracks", exceptions = ":strongarm_shared_exceptions", ...)
```

- **The macro tells the two by the label's extension.**
- **Every block and variant still extracts for itself,** as today: the entries
  that are its own, on its processes, into its own files, of each check, of each
  kind of estimate, and of what marks it unfinished. Two readers of one file can
  list different shortfalls and take different estimates on one process, so no
  output of an extraction is shared. The shared target replaces the finalizer's
  alone: it gives each reader's extraction the file and every reader's facts.
- **Each block and variant declares its facts,** a target without dependencies
  that holds its processes, whether it has a layout and a verification, its
  `unfinished`, and the label of the exceptions that it names, as a string.
  `ledare_exceptions` reads the facts of its `targets`, so each extraction's
  validator checks the file against every reader, as the finalizer lets it
  today. A block depends on its extraction, the extraction on the shared target,
  and that on facts alone.
- **The readers are held both ways.** The finalizer finds who reads a file; a
  list could be wrong. So `ledare_exceptions` fails for a target of its list
  whose facts name another exceptions or none, and an extraction fails for a
  shared target whose list lacks its own target, as it fails today for a reader
  that the finalizer didn't register.
- **A file is read one way.** The finalizer groups readers by their file,
  however they name it; here one target could name the file that a shared target
  holds. The validator refuses a file without `target:` lines and holds them
  equal to its readers, so the target that names the file alone fails for the
  others' lines, or the shared target's readers for its line.
- **The names don't meet.** A block's own extraction is `name_exceptions` today,
  the name that a shared target would most naturally take. It becomes
  `name_exceptions_extract`.
- **The file is unchanged,** `target:` lines and all, which each extraction
  holds to `targets`.

Three attributes become entries of the file, each scoped by `target` and `pdk`
as the others are. An override gives a number, or for an estimate of several
figures one a figure, as its dict does today, and the validator still refuses an
estimate that a target both declines and overrides:

```
transient_figure {
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.05
  duty: 0.05
  why: "..."
}
estimate_override {
  pdk: "sky130A"
  estimate: "estimated_gate_body_voltage"
  figure {
    name: "core: pmos"
    value: 2.45
  }
  why: "..."
}
estimate_decline {
  estimate: "estimated_resistor_mismatch"
  why: "..."
}
```

**No simulation reads the exceptions file.** A target's extraction writes, for
each of its processes and each kind of estimate (mismatch, stress, planned), a
file of what today's command line holds and nothing else: the names declined and
each override's name and value, sorted, without a reason. The simulation actions
read that file. Bazel keys an action on its inputs' contents, so an edit of a
reason, of a comment or of another entry reruns the extraction alone, as a
comment in a parameters file reruns its first stage alone (blocks.md,
"`ledare_block` states a block's loading-time facts, ..."), and as the
extraction's file of the electromigration opt-out does. The tests, the sign-off
table, the qualification table's binary and its launcher and the sign-off view's
data read the entries with their reasons from files of their own; the sweep
reads the estimates' names and values, as it does today, and the transient
figures with their reasons. The qualification table's two get the reasons when
the macro expands today, so they become a rule's.

**The paths of what a simulation reads don't depend on the exceptions.** Every
block and variant has an extraction, of no file where it names none, whose files
of estimates are then empty. So a block's first exceptions file, for a shortfall
that no simulation reads, changes neither a path nor a byte of a pool's inputs.

**The planned estimates reach the pool through the answers' compile.**
`_planned_answers` chooses at analysis today: the PDK's shared answers file
where the block takes none of the estimates that planning reads, and else a file
that it compiles from them. A rule can't read the extraction's file when it
chooses, and choosing by whether the block has exceptions would rerun its pools
when it gained its first. So every target compiles its answers, from its
extraction's planned file for the process, at a path of its own. That is so for
both answers files that it makes of them, the pool's programs' and the
electromigration report's. A block that takes no planned estimate then reads
files of its own with the shared files' contents, which no edit of a reason
changes. The paths are new, so every block's pools rerun once, when the step
lands.

`check_estimates` and `check_transient_figures` fail today when the BUILD file
loads. Their checks move into the validator, which fails when the exceptions
target builds, as it does for every other entry.

### The block's description

The build writes no Python for a block's schematic or its parameters. Two data
files replace the modules:

- **Its generator,** `name_generator.binpb`, what the generated module holds
  today, and as it holds it: the schematic file's text, embedded, with its path
  for a problem's place; the Python module and class of the parameters message,
  which the writer finds in the descriptor set as it does today; the children's
  generator files; and the paths in the runfiles of the front end's and the
  finish's programs. So a generator file names no file but its children's, and
  an action that reads one needs neither the schematic file nor the descriptor
  set. The block's rule, `_block`, writes it, which has the file, the descriptor
  set and the children already, and returns it in `LedareBlockInfo`, where
  `generator` is a module's name today, with the generator files of its
  children, transitively. So every rule that reads the provider has the files
  with no new dependency, and so has a block that isn't finished, whose provider
  is `name_library`'s. A variant's rule forwards its block's.
- **Its description,** `name_description.binpb`, for tests and tools: the
  generator file's path, and the block's built parameters and requirements on
  each process. A rule writes it from the provider of the target that the checks
  and the parameters library read today: `name`, or `name_library` for a block
  that isn't finished.

One library reads both:

```python
OTA = block.load("//blocks/ota:ota")
parameters = OTA.parameters("sky130A", OtaParameters)
schematic = OTA.generator(parameters, pdk)
```

- **They replace both generated modules.** A test depends on `:ota_description`
  where it depends on `:ota_parameters`.
- **An action reads generator files alone.** The framework's programs, and the
  drawers through a layout's reference, take a generator file's path where they
  take `module:function`. A path makes no file an input, where an import brought
  the modules of a generator's children with it, so each such action declares
  what it reaches: the block's generator file, its children's, transitively,
  from the provider, and those of the blocks that `--other` names, which the
  `_depended_on` aspect gathers where it gathers their modules today
  (`_other_arguments`). The block's code keeps the protos' modules and the two
  programs in its runfiles. The matching origins' action still reads generators
  and one process's parameters, not the description, whose requirements and
  other processes would otherwise become its inputs.
- **A generator file is its block's, not its schematic's.** Two blocks on
  `ota.schi` each have one, so no target is shared, and
  `<stem>_schematic_module`, `<stem>_schematic_descriptors`,
  `shared_module_problems` and `_module_descriptors_deps` go, with the rules
  that a schematic's stem is a Python identifier and names no file of `srcs`.
- **A generator object has the identity that a module's has today.** A generator
  file states it: the block's package and its schematic file, with the
  parameters message and the children's identities, which is what one module is
  of. The loader makes one object an identity. So `ota` and `ota_low_offset`
  still share a generator, a block and its variants do, and a specimen in
  another package has its own, and the comparisons by identity in the children
  test, the matching origins, the sweep and a layout's child cells hold as they
  do. Step 1's tests hold the shared file's case and the variant's.
- **Each block keeps its circuit test.** `name_generated_module_test` holds the
  circuit that the generator builds from the block's parameters to the actions'
  on each process. It stays, one shared program on the block's description.
- **A fixture writes one without a block.** `ledare/tests/schi_test` calls
  `generated_module` itself; the action that writes a generator file is a rule
  too, for it.
- **The caller names the message's class.** ty infers it from the generated
  module today.
- **The description is `testonly`,** and the purity test refuses the loader's
  import, as it does the parameters library's.

A schematic needs no target of its own: with the module gone, nothing that a
block builds from its schematic file is keyed by the file.

### Goldens

`layout_golden` is the label of a file that exists, a source file of the calling
package, which `--update` writes. Updating is unchanged:
`bazel run :<name>_layout_golden -- --update`, and `golden_update` by tag. A new
golden is an empty file first: the test's analysis passes for a label of a
missing file, but its build fails with Bazel's "missing input file", which names
the file and not the fix, so the guides give it: `touch` it, then `--update`.
The golden's parser reads an empty file as one with no entries, and `--update`
writes it (`ledare/layout/golden/golden.rs`), so the test needs no change. The
test's arguments refuse a golden file other than the source file at the path
that `--update` writes, such as a generated file there, which the test would
read while `--update` wrote another.

### Visibility

Every target that the macros make states its visibility, so that the port
changes none for a call from a BUILD file, which every call is today, but that
`//ledare`'s own package now sees them all, as a symbolic macro's targets are
declared there:

- **A target that takes the package's default today** takes
  `native.package_default_visibility()`.
- **Every other target takes what it states today, with the calling package,**
  `native.package_relative_label(":__pkg__")`. A legacy macro's target is
  visible to its own package whatever it states; a symbolic macro's is visible
  to what it states alone. So a target that is `//visibility:private` today
  takes the calling package, and one that states a list takes the list and the
  calling package: `_UNFINISHED_USERS`, and the `//framework_tests/private` of
  `name_<pdk>_gds_files` and of four more.
- **A hand-written alias of a block's companion grants it to Ledare.** A parent
  that names an alias as a child, as `aliased_parent` names `:leaf_alias` in
  `ledare/tests/parameters_view_test`, has the macro derive
  `leaf_alias_schematic` and `leaf_alias_schematic_circuits`, which the BUILD
  file declares as aliases too. The alias that the attribute names is checked
  from the caller, and the derived ones from `//ledare`, which a private alias
  refuses. So a companion alias states `//ledare`'s package in its visibility,
  which step 9 gives the fixture's.
- **`native.exports_files(srcs + [layout])` goes,** and a block's layout file
  (`.stk`, `.stk.star`) takes its package's default visibility, as the block's
  other files do, where the macro exported it private
  ([The user's decisions](#the-users-decisions), 16): the one visibility that
  the port doesn't keep.
- **`ledare_measurement`'s `name_library` is visible to Ledare's macros,** whose
  targets name it by a derived label.
- **A variant's targets name its block's by derived labels,**
  `<block>_schematic` and `<block>_measurement_types`. Between two symbolic
  macros of `//ledare` those are visible, also where the block is private, as a
  fixture of `ledare/tests/variant_test` is. A symbolic variant of a legacy
  block is refused them, so the two macros change together.
- **Under a macro that wraps them it exports more.**
  `native.package_default_visibility()` is the BUILD file's package's also where
  a symbolic macro makes the call, so it exports what the wrapper leaves
  private. The user accepts that for `ledare_sweep`, whose targets are scratch.

Tightening comes after: a framework target that only the macros bind needs
`//ledare`'s visibility alone, and a generated target that no BUILD file names
needs none.

### Check suites

The macros stop declaring the package's suites. Each block and variant declares
`name_<check>_tests`, with the check's tag and no `tests`, which runs every test
of its package with the tag. `//blocks:<check>_tests` names the suite of the
block that each package is named after; all 18 packages under `blocks/` have
one.

### What the macros take

| Today | Becomes |
| -- | -- |
| `spec = spec_of_data(...)` | `verification = ":<name>_verification"` |
| `parameters_type` | `parameters_message` |
| `parameters`, `requirements` (dicts) | Gone; `ledare_values` writes a file |
| `parameters_files`, `requirements_files` | `attr.string_keyed_label_dict` |
| `children` | `attr.string_keyed_label_dict` |
| `simulations = simulation_schedule(stages = N)` | `simulation_stages = N` |
| `transient_figures`, `estimate_overrides`, `declined_estimates` | Entries of the exceptions file |
| `exceptions` | A `.txtpb` file, or a `ledare_exceptions` target |
| `layout_golden` (a path, found by `glob`) | The label of a file that exists |
| A process named by an empty dict | `processes = [...]` |
| `unsimulated`, `unfinished`, `has_layout`, `layout`, `schematic`, `srcs`, `deps`, `size`, `shard_count`, `subcell_depth`, `golden_spdx`, `layout_edit`, `visibility` | Unchanged, typed |

Every attribute is `configurable = False`: the macros read each to choose their
targets. A label attribute reaches the implementation as a `Label`, so the
helpers that take a BUILD file's string change with it, keeping what they check:
`layout_problem`, `_schematic_of`, `_measurement_types_of`, `_label_texts`, the
purity test's `$(rootpaths ...)` of `srcs`, `ledare_variant`'s check that
`block` is a string, `layout_golden_problem`'s that `layout_golden` is a path,
and what `ledare_block` makes of `layout`, its `endswith` and the paths from the
workspace's root that it gives the checks' `layout_files` and the stick edit's
`--source`. The docstrings become the macros' `doc` and their attributes'.

### What goes

`spec_of_data`, `simulation_schedule` as an attribute's value (the
`block_info_test`s that state a schedule by it state its stages), the generated
schematic module and its rules, the parameters library, the exceptions readers'
finalizer and its sentinel, every `native.existing_rule` that the macros reach
(the package suites', `_merged_parameters`', whose duplicate Bazel reports
itself, and `_check_exceptions`', which the extraction's rule checks again), the
goldens' `glob`, `native.exports_files`, the type checks of
`block_attributes.bzl` that Bazel now makes, and the checks of estimates and
transient figures in `listing.bzl` that the validator takes.

## Steps

Each step is a change of its own. All but the last are legal under the legacy
macros, and each runs `bazel test //...`, `bazel test //framework_tests/...`
where that would omit it, the format check and the markdown links' lint. Each
also moves the tests that call the rules or read the provider themselves
(`rules_for_tests`, `block_info_test`) and the labels of the targets that it
renames, with what it changes.

1. **The generator file, the description and their loader.** Have `_block` write
   the generator file and carry its children's, add the description and the
   loader, and move to them the framework's programs, the drawers' import, the
   `schi_test` fixture and the hand-written tests, giving each action that runs
   a generator the files that it reaches. Keep each block's circuit test on one
   shared program, and test a generator's identity for two blocks on one file
   and for a variant. Then delete the generated schematic module and the
   parameters library.
2. **`ledare_values` and the fixtures' helpers.** Move every inline dict,
   holding each target's built parameters and requirements byte for byte to what
   they were, which finds a variant whose dict undid what its file or its block
   left. Keep the checks of what a variant may set on what it states, its file's
   fields and its dict's keys, which a test of a refused key holds. Add
   `processes`, say how the parameters view names where a value is from, then
   delete `parameters` and `requirements`.
3. **Free the word.** Make the renames of [The word](#the-word), with their
   citations, imports and labels.
4. **`ledare_verification`.** Replace `spec_of_data` and `simulation_schedule`,
   in the blocks and in `ledare/signoff/fixture_specs`; keep the two sets of
   Python apart and each block's `name_measurement_types`; rename
   `parameters_type` and `requirements_type`; and move the labels of the
   descriptor sets that `framework_tests`' format tests name.
5. **`ledare_exceptions`.** Add it and the facts targets, give each extraction
   its readers from them, rename a block's own extraction, and delete the
   finalizer.
6. **Transient figures into the exceptions file.** They reach no simulation: the
   voltage test, the sweep, the sign-off table and the sign-off view's data read
   them, each through a file of arguments.
7. **Estimates into the exceptions file,** with an extraction for every target,
   the files that the simulations read, every target's compile of both answers
   files from the planned file, the pool's programs' and the electromigration
   report's, the qualification table's binary and launcher on the reasons' file,
   the mismatch estimates of the in-process pool's tests (`_pool_inputs`) from
   the extraction's file, and the test that holds them.
8. **Visibility, goldens, suites and what a symbolic macro refuses.** State
   every target's visibility, with the calling package in each; delete
   `native.exports_files`, the goldens' `glob` and the `native.existing_rule` of
   `_merged_parameters` and `_check_exceptions`; and declare the suites by
   block.
9. **The macros,** both in one change, with the helpers and the checks that take
   a label as a string, and with the grant to Ledare on the hand-written aliases
   of a block's companions. A symbolic variant can't name a legacy block's
   targets by a derived label, so neither goes first.

## Acceptance

- `ledare_block` and `ledare_variant` are `macro(...)`, and `ledare/ledare.bzl`
  calls `native.existing_rule`, `native.existing_rules`, `native.glob` and
  `native.exports_files` nowhere that they reach.
- A query of every rule that the two macros make finds none whose name its
  macro's doesn't prefix.
- A test under `framework_tests/public_api/` wraps `ledare_block` and
  `ledare_variant` in a symbolic macro of its own.
- A test builds every action that reads one of the extraction's files of
  estimates or a compiled answers file, edits the block's exceptions, and builds
  again: its spec pool, which reads its mismatch and its stress estimates; its
  symmetry pool and readings, which read its mismatch estimates; and its
  electromigration pool and its readings, its hot carrier check's pool of
  channels, and every report that reads a compiled answers file, which the
  planned estimates reach through the answers' compiles. None of their actions
  runs after an edit of a reason, of a comment, of an entry of another process
  or of an estimate that the action doesn't read, nor after a block's first
  exceptions file, for a shortfall that none of them reads, is added or removed;
  each runs after an edit of a value that it reads.
- Step 2 changes no byte of any target's built parameters or requirements.
- A variant that is private to its package, and one in another package than its
  block, build as symbolic macros.
- No BUILD file of a block holds a nested dict of values, and no build action
  writes a Python module of a block's schematic or of its parameters.
- The full suite, the lint build and the format check pass, and no layout golden
  changes.

## What it changes of the decisions

- **blocks.md, "Internal framework targets default to `//ledare:internal`,
  ..."**: the rejected conversion becomes the decision, and the public surface
  it lists shrinks as visibility is tightened.
- **blocks.md, "A block's schematic is a file: ..."**: the generated module and
  its sharing go.
- **blocks.md, "A test or binary reads a block's parameters and requirements
  from its parameters library, ..."** and decisions.md, "Tests and tools read
  built parameters and requirements": replaced by the description and its
  loader.
- **blocks.md, "A .bzl file of blocks' values holds data and simple composition,
  ..."**: stands; the values reach a block through `ledare_values`.
- **blocks.md, "Generated checks have a tag per check and aggregate suites
  ..."**: the suites are each block's.
- **blocks.md, "`ledare_block` states a block's loading-time facts, ..."** and
  "A variant is made from its block's target: ...": the attributes change as
  above.
- **blocks.md, "A block's parameters and requirements are compiled to
  deterministic binary protos by a two-stage native pipeline, ..."**: the merge
  of a dict is `ledare_values`', before the block's first stage.
- **blocks.md, "A block's or variant's parameters and requirements view is a
  manual target per process ..."**: the view says where a field's value is from,
  a file or the BUILD file's dict, which it reads both of today.
- **blocks.md, "A block declines one of Ledare's estimates in
  `declined_estimates`, with why, ..."**: both are entries of the exceptions
  file.
- **schematics.md, "A variant states its parameters as what differs from its
  block's, ..."**: a variant states them in files, and can't empty a list of its
  block's.
- **schematics.md, "Python imports the generator of a schematic file from a
  module that the build writes"**: replaced.
- **specs.md, "A block's bench and spec are data, ..."**: `spec_of_data` becomes
  `ledare_verification`.
- **[signoff.md](../../internal/decisions/signoff.md), "A check's accepted
  shortfalls and opt-outs live in the target's exceptions file; ..."** and "A
  block may hold its devices' transients to a figure of its own, ...": the
  figures and the estimates are entries. Step 3 renamed the file from
  `verification.md`.
- **docs/concepts.md** defines verification, and docs/writing_a_block.md,
  docs/bench_format.md, docs/sweeps.md and docs/layout.md state the new API.
- **[bazel_sweeps.md](../bazel_sweeps.md)** reads a block's declines and
  overrides from its provider at analysis (`inherit_estimates`); it passes the
  extraction's files instead.

## Risks

- **Simulations rerun where they didn't.** If the files that the simulations
  read hold more than today's command lines do, an edit of a reason reruns them.
  The acceptance test holds this. Each step that changes an action's inputs or
  command line reruns it once when it lands: steps 1 and 7 do for the pools. The
  user accepts a rerun once.
- **A variant loses a way to state a value.** One whose dict emptied a list or a
  map of its block's, or set a `oneof` back, couldn't after step 2, which finds
  it by its built file.
- **A target becomes invisible without an error at its declaration.** A target
  that a BUILD file names and that the port leaves without visibility fails only
  where it is used. Step 8 lands before the macros change for this.
- **Errors move.** A misspelled field of `ledare_values` is reported against the
  generated file, and a malformed estimate when the exceptions build, not when
  the BUILD file loads.
- **Typing is weaker in tests.** A caller of the loader names the message's
  class, where ty inferred it.
- **The fixtures' helper spreads.** It is today's inline API as a legacy macro,
  which its visibility keeps to Ledare's tests.
- **Names beside the block's.** `ota_verification` and
  `strongarm_shared_exceptions` begin with a block's name, as `ota_proto` does.
  Bazel doesn't enforce the prefix as exclusive, but says that lazy evaluation
  will be impaired in such packages.
- **The size of it.** Steps 1, 2 and 4 each touch most BUILD files of blocks and
  fixtures.

## Open questions

01. **Does the merge separate cleanly into `ledare_values`?** The block's second
    stage also fills in its children's parameters and checks requirements
    against the spec's message, which stay the block's.
02. **What does `ledare_values` write,** a `.txtpb`, which a person can read, or
    a `.binpb`, which the merger writes today?
03. **Is `processes` the attribute for a process without a file?** It replaces
    the empty dict, and wasn't discussed beyond that.
04. **Does a verification's `deps` give every fixture's descriptor set,** as the
    hand-declared `<block>_format_descriptors` does? The blocks' were read; the
    fixtures' weren't.
05. **Is `ledare_verification` a rule or a macro?** Either way its two sets of
    Python stay apart, as two targets or two providers.
06. **Does the exceptions validator make cross-reader checks** that the facts
    targets don't carry?
07. **Does an overlay need to state what it clears?** No variant found empties a
    list or a map of its block's, and step 2's comparison finds any that undoes
    something. If one must, the overlay names the fields that it clears, and the
    variant's merge clears them where it applies the file.
08. **How does the parameters view name where a value is from?** It tells a
    file's value from the BUILD file's dict today. `ledare_values` could hand
    the view its two sources, or the view could name the generated file.
09. **Are there more readers of the generator** than
    [Where the code stands](#where-the-code-stands) lists? The Python that
    imports one wasn't counted exhaustively.
10. **The files' names.** `name_generator.binpb` and `name_description.binpb`
    are placeholders; [bazel_sweeps.md](../bazel_sweeps.md) uses "manifest" for
    another file.

## Not chosen

- **A legacy wrapper around a symbolic core.** No BUILD file would change, but
  the public symbol would stay a legacy macro that looks the package over and
  registers a finalizer, which a symbolic macro can't call. One that did neither
  could be called.
- **A module of each block, under the block's name,** and **a schematic target
  that owns the module.** Both keep a Python module that the build writes; the
  user wants none.
- **`ledare_package()`, a finalizer that each block package calls.** A line in
  every package for what two targets of the package need.
- **`exceptions_readers` on each target that shares a file.** The same list as
  `ledare_exceptions`', stated once a reader.
- **An exceptions file a target.** The shared files' entries mostly apply to
  every reader, with long reasons that would be written twice.
- **Each reader validating the file from its own view.** No new API, but a
  `target:` line for what no longer reads the file would stand, and a variant
  that forgot its `exceptions` would fail its checks without saying why.
- **Inline values as textproto strings on the block macros.** Compact for
  fixtures, but a second way to state values, and shared values would be text
  built by `%`.
- **Shared values written by `write_file`.** Text templating in BUILD files, and
  the generated file would have to hold the block's own limits too.
- **The bench and spec as attributes of the block.** Simpler for one block, and
  few blocks share both. But the pair then has no name of its own, and those
  that share repeat four attributes, as a BUILD file can't spread keyword
  arguments.
- **`ledare_values` writing a variant's whole merged file.** It would keep a
  dict's power to empty a list, but the variant's merge would then have to skip
  its block's values, and couldn't check which fields the variant itself set.
- **`ledare_qualification`.** It matches the qualification table, but in the
  industry the word means reliability qualification of silicon.
- **`ledare_spec_check`.** Already Ledare's phrase for a run, but it keeps
  "spec" for the pair.
- **`estimate_overrides` and `declined_estimates` left as attributes.** The last
  JSON in a block's BUILD file, for what the exceptions file states the same way
  for every other claim.
- **A JSON helper, `values(...)`, on the block macros' own attributes.** The
  encoding at every call, in the macro that is to be files alone.

## Left for later

- **`process` as data,** a file that the verification names, where it names a
  Python module's library.
- **`parameters_files` renamed `parameters`,** now that no dict has the name.
- **The qualification table renamed** for the verification that it reports.
- **A variant's changes stated one by one,** each a field's path with a value or
  a clear, where a variant's file is merged over its block's by the fields that
  it sets. It would let a variant empty a list, and say what a variant sets by
  the paths. It changes the format of every variant's files, so it is a proposal
  of its own.
- **Visibility tightened,** as [Visibility](#visibility) says.
- **A block's companions carried by its provider,** where the macros derive
  their labels from its name. It would end the grants to Ledare that a derived
  label needs, on a measurement's library and on an alias's companions.
- **Lazy evaluation,** when Bazel has it, and the names beside a block's that
  would impair it.

## The user's decisions

In the discussion of 2026-12-02 the user decided:

01. The macros are fully symbolic, with no legacy wrapper.
02. `spec_of_data` goes. The bench and the spec are a target, named
    `ledare_verification`, and the churn of renaming Ledare's present uses of
    "verification" is accepted for the industry's word.
03. The attribute of the measurement types is `measurements`: it is a list of
    targets, not of types.
04. `parameters_type` and `requirements_type` become `parameters_message` and
    `requirements_message`.
05. The generated schematic module is deleted, not kept under another name, and
    the parameters library goes with it.
06. Values are files. A dict reaches a block through a macro outside
    `ledare_block` that writes a file, and fixtures stay compact through a local
    helper.
07. `transient_figures` moves into the exceptions file, and `estimate_overrides`
    and `declined_estimates` with it, provided that the simulations' cache
    granularity is kept by a file that holds only what they read.
08. A shared exceptions file is a target that names its readers.
09. A schematic gets no target of its own.
10. A golden file must exist; creating and updating one must stay easy.
11. Visibility is preserved exactly, by `native.package_default_visibility()`
    and the calling package, but for a block's layout file (16).
12. What `//blocks` itself needs for the aggregate suites matters less than what
    each block's package states.
13. A simulation that reruns once, when a step lands, is acceptable.
14. Under a macro that wraps the block macros, exporting what the package's
    default exports is acceptable for a sweep, whose targets are scratch.
15. A variant's file merged over its block's by which fields it sets isn't how
    the user would have a variant state its values, but changing that is outside
    this proposal.

After step 8's review, the user decided:

16. A block's layout file (`.stk`, `.stk.star`) is visible to its package's
    default visibility. A symbolic macro can't export a file that the block's
    name doesn't prefix, and the user preferred no `exports_files` line in each
    block's BUILD file to keep it private. Another block of a package that the
    default admits could then name a layout file directly.
