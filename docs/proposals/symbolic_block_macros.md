<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: `ledare_block` and `ledare_variant` are symbolic macros, on a block API of files and targets

Status: proposed on 2026-12-02, from a design discussion with the user, whose
decisions are recorded in [The user's decisions](#the-users-decisions).
[What was measured](#what-was-measured) reports probes in a throwaway workspace
on Bazel 9.3.3, which isn't kept, and a `bazel query` of this repository at main
`435a57e5c`; the rest is from reading the code. Nothing is built.
[Open questions](#open-questions) lists what was not verified.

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
  ([bazel_sweeps.md](bazel_sweeps.md)) makes variants, so it needs the variant's
  implementation to be callable from a symbolic macro.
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
- **PDK packaging** ([pdk_packages.md](pdk_packages.md)).

## Where the code stands

- **The macros.** `ledare_block` and `ledare_variant` are `def`s in
  `ledare/ledare.bzl`, about 1,230 and 310 lines, most of it docstring. Their
  helpers (`_block_checks`, `_layout_targets`, `_library`) are plain functions,
  which a symbolic macro's implementation can call unchanged.
- **Call sites.** 114 blocks in 41 BUILD files and 39 variants in 19: 21 blocks
  and 6 variants under `blocks/`, 2 blocks under `framework_tests/`, the rest
  fixtures under `ledare/tests/`.
- **Arguments without an attribute type.** `spec = spec_of_data(...)`, 103 uses,
  18 through a shared constant; `parameters`, 74 blocks and 36 variants;
  `requirements`, 13 and 5; `transient_figures`, 4; `estimate_overrides`, 3;
  `simulations = simulation_schedule(...)`, 6.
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
  are shared by 33 blocks. Six framework programs import it by
  `--generator=module:function`, the parameters library imports it for the
  parameters' class, and 73 hand-written Python files import one, all tests or
  `testonly` tools. No `ledare_block` passes a non-empty `srcs`.
- **The parameters library.** `name_parameters.py`, which 62 Python files import
  and about 100 BUILD labels name.
- **Package-wide targets.** `_package_check_suites` declares 23
  `ledare_<check>_tests` suites once a package, which `//blocks:<check>_tests`
  aggregates, and `_register_exceptions_readers` registers a finalizer that
  gives each exceptions extraction every reader of its file. Both find what the
  package has with `native.existing_rule`.
- **Exceptions files.** 52 files, 18 read by more than one target, five of them
  under `blocks/`. Most entries of a shared file apply to every reader: 25 of 26
  of the StrongARM's, 19 of 30 of the double tail's.
- **Estimates reach simulations.** `estimate_arguments` puts
  `--declined-estimate=<name>` and `--estimate-override=<name>|<value>` on the
  command lines of the spec's pool, the symmetry inputs and the pool's planning,
  each given only the estimates of its kind, and none its reason. About a dozen
  rules read the two attributes. `transient_figures` reaches the voltage test,
  the sweep and the sign-off table, and no action.
- **"Verification" today.** One decisions file,
  `docs/internal/decisions/verification.md`, which 166 citations name, and one
  proto, `ledare/signoff/verification.proto`, which re-exports every layout
  check's report (about 380 identifiers). The guides say "checks" and
  "sign-off".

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
  low-offset OTA's are. Blocks that share one name one label, where 18 fixtures
  pass a constant struct today.
- **It builds what `name_data_spec`, `name_hooks_spec`, `name_spec_deps` and
  `name_measurement_types` are today,** and the descriptor set that a block
  declares by hand as `<block>_format_descriptors`, from its `deps` and the
  measurement proto.
- **It can't depend on the block that names it,** so it states
  `parameters_message` and its proto `deps` itself. The block's rule refuses a
  verification whose `parameters_message` isn't its own.
- **The values of the requirements stay the target's.** The verification carries
  the message; a block and each variant of it state their own files.
- **"Spec" keeps its narrow meaning.** The `.spec` file, a spec check (each run
  of a verification, before layout and after it, on a process) and the
  `ledare_spec_tests` suites keep their names.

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
| `ledare/signoff/verification.proto` | `ledare/signoff/reports.proto` |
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
    message = "blocks.strongarm.StrongarmRequirements",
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
- **It is the block's second stage, lifted out.** `_block_parameters` already
  merges a JSON dict over a compiled file by the message's descriptor, with
  errors that name the field's path. The block's file attributes already take a
  generated file.
- **For a variant it takes `block`** in place of `message` and `deps`, and reads
  the message and its descriptors from the block's provider, as a variant's
  parameters do today. That makes no cycle: the variant depends on the block and
  on the file.
- **Its name isn't `<block>_...`,** which is the block's macro's prefix.
- **A target's processes.** With no dict whose keys name them, a target that
  states no file on a process states `processes = [...]`: a parent whose
  parameters are all its children's, and a variant that keeps a process as its
  block has it.

Fixtures keep their one line through a helper of their own, a legacy `def` in
`ledare/tests/`, beside `pdk_parameters_files`, which does the same for lengths
that a PDK gives:

```python
def fixture_block(name, parameters = {}, parameters_message = None, deps = [], **kwargs):
    ledare_values(
        name = "values_" + name,
        message = parameters_message,
        deps = deps,
        values = {pdk: json.encode(v) for pdk, v in parameters.items()},
    )
    ledare_block(
        name = name,
        parameters_files = {pdk: ":values_%s_%s" % (name, pdk) for pdk in parameters},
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
    name = "strongarm_exceptions",
    src = "strongarm_exceptions.txtpb",
    targets = [
        ":strongarm",
        ":strongarm_four_tracks",
    ],
)

ledare_block(name = "strongarm", exceptions = ":strongarm_exceptions", ...)
ledare_variant(name = "strongarm_four_tracks", exceptions = ":strongarm_exceptions", ...)
```

- **The macro tells the two by the label's extension.**
- **Each block and variant declares its facts,** a target without dependencies
  that holds its processes, whether it has a layout and a verification, and its
  `unfinished`. `ledare_exceptions` reads the facts of its `targets`, so the
  validator checks the file against every reader, as the finalizer lets it
  today, and a block depends on the extraction, never the reverse.
- **The file is unchanged,** `target:` lines and all, which the extraction holds
  to `targets`.

Three attributes become entries of the file, each scoped by `target` and `pdk`
as the others are:

```
transient_figure {
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.05
  duty: 0.05
  why: "..."
}
estimate_override {
  pdk: "gf180mcuD"
  estimate: "estimated_resistor_mismatch"
  value: 2.5
  why: "..."
}
estimate_decline {
  estimate: "estimated_resistor_mismatch"
  why: "..."
}
```

**No simulation reads the exceptions file.** The extraction writes, for each
process and each kind of estimate (mismatch, stress, planned), a file of what
today's command line holds and nothing else: the names declined and each
override's name and value, sorted, without a reason. The simulation actions read
that file. Bazel keys an action on its inputs' contents, so an edit of a reason,
of a comment or of another entry reruns the extraction alone, as a comment in a
parameters file reruns its first stage alone (blocks.md, "`ledare_block` states
a block's loading-time facts, ..."), and as the extraction's file of the
electromigration opt-out does. The tests, the tables and the sweep read the
entries with their reasons from files of their own.

`check_estimates` and `check_transient_figures` fail today when the BUILD file
loads. Their checks move into the validator, which fails when the exceptions
target builds, as it does for every other entry.

### The block's description

The build writes no Python for a block. A rule writes a data file from the
block's `LedareBlockInfo`, `name_description.binpb`: its schematic file, its
parameters message and descriptor set, its children's descriptions, the paths of
the front end's and the finish's programs, and its built parameters and
requirements on each process. One library reads it:

```python
OTA = block.load("//blocks/ota:ota")
parameters = OTA.parameters("sky130A", OtaParameters)
schematic = OTA.generator(parameters, pdk)
```

- **It replaces both generated modules.** The framework's programs take the
  description's path where they take `module:function`, and a test depends on
  `:ota_description` where it depends on `:ota_parameters`.
- **It is the block's, not the file's.** Two blocks on `ota.schi` each have one,
  so nothing is shared, and `<stem>_schematic_module`,
  `<stem>_schematic_descriptors`, `shared_module_problems`,
  `_module_descriptors_deps` and the block's `name_generated_module_test` go,
  with the rules that a schematic's stem is a Python identifier and names no
  file of `srcs`. One test of the loader holds what the 114 tests held.
- **Identity is the block's label.** The loader gives one generator a
  description, so the children and matching checks' comparison of generators
  holds, and whose code a module is follows the label, not a Python module's
  name.
- **The caller names the message's class.** ty infers it from the generated
  module today.
- **It is `testonly`,** and the purity test refuses its import, as it does the
  parameters library's.

A schematic needs no target of its own: with the module gone, nothing that a
block builds from its schematic file is keyed by the file.

### Goldens

`layout_golden` is the label of a file that exists. Updating is unchanged:
`bazel run :<name>_layout_golden -- --update`, and `golden_update` by tag. A new
golden is an empty file first, as a label of a missing file fails the test's
analysis: `touch` it, then `--update`. The test treats an empty file as one not
yet written.

### Visibility

Every target that the macros make states its visibility, so that the port
changes none:

- **A target that takes the package's default today** takes
  `native.package_default_visibility()`.
- **A target that is `//visibility:private` today** takes the calling package,
  `[native.package_relative_label(":__pkg__")]`. Inside a symbolic macro,
  `//visibility:private` would hide it from its own package.
- **`_UNFINISHED_USERS` adds the calling package,** which a legacy macro's
  targets had without saying.
- **`native.exports_files(srcs + [layout])` goes.**
- **`ledare_measurement`'s `name_library` is visible to Ledare's macros,** whose
  targets name it by a derived label.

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
targets. The docstrings become the macros' `doc` and their attributes'.

### What goes

`spec_of_data`, `simulation_schedule`, the generated schematic module and its
rules, the parameters library, the exceptions readers' finalizer and its
sentinel, the package suites' `native.existing_rule`, the goldens' `glob`,
`native.exports_files`, the type checks of `block_attributes.bzl` that Bazel now
makes, and the checks of estimates and transient figures in `listing.bzl` that
the validator takes.

## Steps

Each step is a change of its own. All but the last are legal under the legacy
macros, and each runs `bazel test //...`, `bazel test //framework_tests/...`
where that would omit it, the format check and the markdown links' lint.

1. **The description and its loader.** Add them, move the framework's programs
   and the hand-written tests to them, then delete the generated schematic
   module and the parameters library.
2. **`ledare_values` and the fixtures' helpers.** Move every inline dict to
   them, add `processes`, then delete `parameters` and `requirements`.
3. **Free the word.** Rename `verification.md` to `signoff.md` and
   `verification.proto` to `reports.proto`, with their citations and imports.
4. **`ledare_verification`.** Replace `spec_of_data` and `simulation_schedule`,
   and rename `parameters_type` and `requirements_type`.
5. **`ledare_exceptions`.** Add it and the facts targets, and delete the
   finalizer.
6. **Transient figures into the exceptions file,** which reach no action.
7. **Estimates into the exceptions file,** with the files that the simulations
   read and the test that holds them.
8. **Visibility, goldens and suites.** State every target's visibility, delete
   `native.exports_files` and the goldens' `glob`, and declare the suites by
   block.
9. **The macros.** `ledare_variant` first, which has no schematic and no
   verification of its own to make, then `ledare_block`.

## Acceptance

- `ledare_block` and `ledare_variant` are `macro(...)`, and `ledare/ledare.bzl`
  calls `native.existing_rule`, `native.existing_rules`, `native.glob` and
  `native.exports_files` nowhere that they reach.
- A query of every rule that the two macros make finds none whose name its
  macro's doesn't prefix.
- A test under `framework_tests/public_api/` wraps `ledare_block` and
  `ledare_variant` in a symbolic macro of its own.
- An extraction test edits a reason, a comment and an unrelated entry, and holds
  the files that the simulations read byte for byte.
- No BUILD file of a block holds a nested dict of values, and no build action
  writes a Python module for a block.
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
- **schematics.md, "Python imports the generator of a schematic file from a
  module that the build writes"**: replaced.
- **specs.md, "A block's bench and spec are data, ..."**: `spec_of_data` becomes
  `ledare_verification`.
- **verification.md, "A check's accepted shortfalls and opt-outs live in the
  target's exceptions file; ..."** and "A block may hold its devices' transients
  to a figure of its own, ...": the figures and the estimates are entries, and
  the file is renamed `signoff.md`.
- **docs/concepts.md** defines verification, and docs/writing_a_block.md,
  docs/bench_format.md, docs/sweeps.md and docs/layout.md state the new API.
- **[bazel_sweeps.md](bazel_sweeps.md)** reads a block's declines and overrides
  from its provider at analysis (`inherit_estimates`); it passes the
  extraction's files instead.

## Risks

- **Simulations rerun where they didn't.** If the files that the simulations
  read hold more than today's command lines do, an edit of a reason reruns them.
  The acceptance test holds this.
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
- **Names beside the block's.** `ota_verification` and `strongarm_exceptions`
  begin with a block's name, as `ota_proto` does. Bazel doesn't enforce the
  prefix as exclusive, but says that lazy evaluation will be impaired in such
  packages.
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
04. **Does a verification's `deps` cover the requirements message** in every
    block, so that the hand-declared `<block>_format_descriptors` can go?
    `framework_tests` names 17 of them from another package.
05. **Is `ledare_verification` a rule or a macro?** It forwards two Python
    libraries, which a rule can do by merging providers.
06. **How does the golden test read an empty file today?**
07. **Do `sweep.py` and `dut.py` read the generator in any way** beyond the flag
    that names it?
08. **Does the exceptions validator make cross-reader checks** that the facts
    targets don't carry?
09. **Does an inline dict anywhere empty a list or set an enum by its name?** A
    rough search found none. Neither matters to `ledare_values`, which keeps the
    dict's semantics, but both would to a later move to text.
10. **The description's name.** `name_description.binpb` is a placeholder;
    [bazel_sweeps.md](bazel_sweeps.md) uses "manifest" for another file.

## Not chosen

- **A legacy wrapper around a symbolic core.** No BUILD file would change, but
  the public symbol would stay a legacy macro that no symbolic macro can call.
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
- **The bench and spec as attributes of the block.** Simpler for one block, but
  blocks that share them repeat four attributes, as a BUILD file can't spread
  keyword arguments.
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
- **Visibility tightened,** as [Visibility](#visibility) says.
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
    and the calling package.
12. What `//blocks` itself needs for the aggregate suites matters less than what
    each block's package states.
