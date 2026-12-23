<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Working with Ledare

Instructions and documentation map for people and coding agents designing,
simulating, laying out and verifying analog blocks with Ledare.

## Reading map

Start with [concepts.md](concepts.md) if you are new to Ledare, then read the
guides that apply to your task:

| Task | Guide |
| -- | -- |
| Understand Ledare's model (blocks, parameters, requirements, intents, layouts) | [concepts.md](concepts.md) |
| Add a block, configure `BUILD.bazel`, parameters, requirements, or variants | [writing_a_block.md](writing_a_block.md) |
| Write or edit a drawn schematic (`.schi`) | [schematic_format.md](schematic_format.md), [schematic_symbols.md](schematic_symbols.md) |
| Write or edit a schematic script (`.schi.star`) | [schematic_scripts.md](schematic_scripts.md) |
| Declare symmetry, matching, coupling, aging, or dummy-switch intents | [intents.md](intents.md) |
| Write or edit a bench (`.bench`) or spec (`.spec`) | [bench_format.md](bench_format.md) |
| Write a custom measurement type | [measurement_types.md](measurement_types.md) |
| Decide where a calculation, an experiment or a check of your own goes | [beyond_the_spec.md](beyond_the_spec.md) |
| Understand simulation pools, populations, operating points, and caching | [simulations.md](simulations.md) |
| Read a block's simulated waveforms and figures as tables with a look (`.look`) | [looks.md](looks.md) |
| Find which of the wiring makes a figure worse after layout | [Which wiring changes a figure](looks.md#which-wiring-changes-a-figure) |
| Run a session's deck by hand, edited, to find why a simulation fails, aborts or surprises | [Running a session's deck by hand](simulations.md#running-a-sessions-deck-by-hand) |
| Write or edit a stick diagram (`.stk`) | [stick_format.md](stick_format.md) |
| Write or edit a procedural layout (`.stk.star`) | [procedural_layouts.md](procedural_layouts.md) |
| Understand rows, pins, passives, layout checks, failures, and goldens | [layout.md](layout.md) |
| Understand routing lowering semantics, statements, and limits | [lowering.md](lowering.md) |
| Partition a large layout into subcells | [Subcells](layout.md#subcells), [Partitioning a large array](procedural_layouts.md#partitioning-a-large-array) |
| Check which analog layout techniques Ledare supports and checks | [layout_coverage.md](layout_coverage.md) |
| Declare a PDK package's sign-off check list, tool, and pool metadata | [pdks.md](pdks.md) |
| Explore device sizes with a sweep | [sweeps.md](sweeps.md) |

## Core rules

- **Keep block code pure and reproducible.** Schematics (`.schi`, `.schi.star`),
  layouts (`.stk`, `.stk.star`), benches (`.bench`), specs (`.spec`), and
  measurement types have no side effects — no file or network I/O, subprocesses,
  environment variable reads, or unseeded randomness. A block's layout is a
  stick diagram or a procedural layout, never Python. Declare all simulation
  work through benches and measurement types; spec checks read prepared results
  and never start simulations.
- **Write a measurement type when the spec strains.** The signs are a script
  that computes the deciding figure from the spec's report, a figure that needs
  a loop or a model, and, where an axis and `derived` values don't serve, many
  bench instances that differ only in how their sources are driven or a long
  expression repeated across expectations. One call of a type can plan several
  simulations and compute across them
  ([beyond_the_spec.md](beyond_the_spec.md#a-figure-from-several-simulations)).
- **Make a script a target before work depends on its answer.** A figure that
  decides whether a design is done belongs in the spec, through a measurement
  type, or in a test that `bazel test //...` runs
  ([beyond_the_spec.md](beyond_the_spec.md#a-check-outside-the-spec)).
- **Don't copy a number from another block's results.** Agree a range that both
  specs take from one file, which the block that it describes holds and the
  other is verified across
  ([beyond_the_spec.md](beyond_the_spec.md#a-number-from-another-block)).
- **Use typed units and dimensions.** Express electrical and physical figures
  with `ledare.Quantity` and a declared dimension
  (`[(ledare.dimension) = "..."]`). Use `ledare.Length` and `ledare.Ratio` for
  exact layout sizes.
- **Keep parameters, requirements, and exceptions separate and explicit.**
  Parameters describe a design; requirements judge it and stay fixed during a
  sweep. Use a sweep, `ledare_sweep`, in a package of your own, to explore
  parameters against fixed requirements ([sweeps.md](sweeps.md)). Use
  `ledare_variant` for another size or use of an existing block.
- **Do not weaken intent to hide layout shortfalls.** The schematic declares
  symmetry and matching intent at the level the design requires; the layout
  chooses techniques to meet it. Passing simulation cannot waive a declared
  intent or physical check. Record accepted shortfalls and check opt-outs with
  reasons in the target's exceptions file
  (`exceptions = "<block>_exceptions.txtpb"`, or a `ledare_exceptions` target
  where several targets read one file).
- **Respect composition boundaries.** Every parent block depends on declared
  child targets (`children = {...}`). Each child draws and qualifies its own
  layout and publishes a checked physical interface (`interface(...)`)
  independently of its parent. An unfinished block (no spec, or listing an
  unfinishing shortfall such as DRC or post-layout failure) cannot be used by
  another block.
- **Keep tables and temporary outputs out of the source tree.** Check reports
  are build outputs. Render sign-off and qualification tables into a temporary
  directory (using `@ledare//ledare/tables:render`) rather than committing
  generated tables.

## Workflow and Bazel

- **Bound Bazel builds and tests with a finite SIGINT timeout**, for example
  `timeout -k 60 -s INT 3600 bazel test ...`. Extracted sweeps and Monte Carlo
  simulations can run for many minutes; an interrupted action starts over. Keep
  test caching enabled and keep source files stable while measurements or sweeps
  are running.
- **Ask a few tests with `run_only`, not a cut spec.** To read a few of a spec's
  tests after a redraw, mark them `run_only = True` rather than editing a copy
  of the spec, or `run_only = <conditions>`, as
  `corners("tt") * temperatures(27)`, to run them at those conditions of theirs
  alone: the checks then simulate those alone, and their transients' sessions
  are the whole check's. A narrowed check always fails its test, after its
  verdict of the marked tests, so never report it as the spec's verdict; remove
  the marks before committing, which a project's `ledare_lint` enforces where it
  lists the `spec` checker ([bench_format.md](bench_format.md#a-spec)).
- **Don't wait for a long suite to try something small.** Use another worktree
  or a second Bazel server, by the guide's commands, as cleaning one up
  carelessly removes the first one's links
  ([beyond_the_spec.md](beyond_the_spec.md#trying-things-while-a-suite-runs)).
- **Fix connectivity before physical sign-off.** For layout changes, fix opens
  and shorts reported by `finish` before debugging DRC and LVS. LVS must pass
  before post-layout simulation can run.
- **Ask the wiring before you redraw it.** When a figure is worse after layout,
  let a look take the wiring out part by part with `wiring_ablation(...)`, and
  read which part does it, rather than reason it out. The devices as drawn can
  be the cause, and the largest capacitance often isn't
  ([looks.md](looks.md#which-wiring-changes-a-figure)).
- **Inspect visual artifacts when needed.** Build the interactive views and
  renders provided by `ledare_block` (`:<block>_<pdk>_render`,
  `:<block>_<pdk>_view`, `:<block>_<pdk>_schematic_view`,
  `:<block>_<pdk>_parameters_view`, `:<block>_<pdk>_verification_view`,
  `:<block>_<pdk>_signoff_view`). See
  [writing_a_block.md](writing_a_block.md#looking-at-a-layout).
- **Update layout goldens where pinned.** Layout goldens are opt-in on
  `ledare_block` and `ledare_variant` (`layout_golden = "<path>"`). After an
  intentional change to what a pinned layout draws (or after adopting new
  parameters), update its golden files with
  `bazel run @ledare//ledare/layout:golden_update -- <target_pattern>` (requires
  a `//:format` target in the calling workspace, which `golden_update` runs on
  the written files) or `bazel run <target> -- --update` followed by formatting
  the updated file (`bazel run //:format -- <file>` where canonical formatting
  is used), and review the diff.
- **Public Bazel surface.** Block-authoring and PDK macros/rules
  (`@ledare//ledare:ledare.bzl`, `@ledare//ledare:pdk.bzl`,
  `@ledare//ledare/toolbox/signoff:tools.bzl`, `@ledare//ledare:values.bzl`,
  `@ledare//ledare/layout/stick/frontend:stick.bzl`,
  `@ledare//ledare/spec/runner:runner.bzl`,
  `@ledare//ledare/spec/look:look.bzl`, `@ledare//ledare/tables:tables.bzl`,
  `@ledare//ledare/layout/golden:spdx.bzl`), formatting and lint macros
  (`@ledare//ledare/format:defs.bzl`), measurement macros and built-in library
  (`@ledare//ledare/spec/measurements:measurement.bzl`,
  `@ledare//ledare/spec/measurements/library:*`), block protos
  (`@ledare//ledare:parameters_proto`, `@ledare//ledare:units_proto`,
  `@ledare//ledare/quantity:quantity_proto`,
  `@ledare//ledare/spec:measurement_proto`,
  `@ledare//ledare/circuit:circuit_proto`), and user CLI tools and views
  (`@ledare//ledare/layout:golden_update`, `@ledare//ledare/tables:render`,
  `@ledare//ledare/spec:datasheet`, `@ledare//ledare/layout/routing:inspection`,
  `@ledare//ledare/view/tabs:tab_view`, `@ledare//ledare/view/layout:gds_view`,
  `@ledare//ledare/view/layout:layout_view`, `@ledare//pdks/<pdk>:render`,
  `@ledare//ledare/view/layout:layout_view_png`,
  `@ledare//ledare/view/spec:bench_view`,
  `@ledare//pdks/<pdk>:ngspice_session_deck`,
  `@ledare//ledare/toolbox/ngspice/session_deck:python`), and the Python library
  that reads a look's tables (`@ledare//ledare/spec/look:tables`) are publicly
  visible to downstream Bazel modules.
