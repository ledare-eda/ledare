<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: every use of a block is a declared, fully tested target

Status: built; steps 0 to 10 are built, and every block with a spec keeps its
limits in a requirements message of its own (commit de3dd7b77, commit
0778d4b5a). The rule is decided; this is its design. It builds on commit
f3c1abb07 and on the golden change, which makes each target's golden pin only
its own parameters; both have merged.

## The buffer, before and after

Before step 8, the buffer's parameter files stated both inverters' sizes:

```text
first { wn { um: 0.84 } wp { um: 2.1 } l { um: 0.15 } }   # the inverter's
second { wn { um: 2.52 } wp { um: 6.3 } l { um: 0.15 } }  # 3x: no target
```

Only the buffer's tests checked the second inverter. The inverter's spec is for
an inverter driving 10 fF: it caps the delay, the energy per cycle (twice that
load's C V²) and the area. At 3× the stage fails that energy budget (69.3 fJ
after layout on sky130A, against 64.8 fJ; gf180mcuD fails from 2×), though it
isn't broken: in the buffer it drives 100 fF, and the buffer meets its own
limits. Its use differs, so it needs a target that states that use.

After the change, the buffer declares the variant that it needs, in its own
package, and names its children:

```starlark
# blocks/buffer/BUILD.bazel
_LOAD = {"farads": 100e-15}  # the load

ledare_variant(
    name = "inverter_x3",
    block = "//blocks/inverter",
    parameters = {  # widths, which the inverter exposes: wn and wp, not l
        "gf180mcuD": {"wn": {"um": 3.0}, "wp": {"um": 7.5}},
        "sky130A": {"wn": {"um": 2.52}, "wp": {"um": 6.3}},
    },
    requirements = {pdk: {"load": _LOAD} for pdk in _PDKS},  # the buffer's
    requirements_files = {  # the delay, the energy and the area, for this use
        "gf180mcuD": "requirements/inverter_x3/gf180mcuD.txtpb",
        "sky130A": "requirements/inverter_x3/sky130A.txtpb",
    },
)

ledare_block(
    name = "buffer",
    ...
    children = {"first": "//blocks/inverter", "second": ":inverter_x3"},
    parameters = {pdk: {} for pdk in _PDKS},  # its stages' are all of them
    requirements = {pdk: {"load": _LOAD} for pdk in _PDKS},
    ...
)
```

The buffer has no parameter files: the build fills in `first` and `second` from
those targets. The buffer's generator and layout don't change, and every cell
that it places has a whole suite. `inverter_x3`'s requirements are the buffer's
use of it: its load, written once for both as `_LOAD` in the buffer's BUILD
file, and in its own files a delay a quarter over what it took alone at that
load, the inverter's energy budget at that load, and its cell's area with a
quarter more, as no use gives the buffer room; driving 100 fF, a cycle takes
1.12 times the load's C V² after layout on sky130A (364 fJ, against 648) and
1.19 times on gf180mcuD.

## The rule

**Every use of a block depends on a declared target, whose whole suite runs at
that use's parameters and requirements.**

A use is an instance of a block in another block's schematic, layout or bench
(`dac_comparator`'s, a block without a spec yet). This is a guideline: the
framework offers `ledare_block` and `children`; a package could bypass them with
a plain `py_library`, but that isn't the intended use.

- **A module made by another block's code** (another `ledare_block`'s generator)
  is a use, and names a target.
- **A module made by the parent's own code** (a generator in its `srcs`, such as
  an array's unit cell) is part of the parent, which the parent's tests check.
  Otherwise every module would need a spec and a bench of its own.
- **Benches** count: a block that a bench places is a condition of the use, a
  requirements field that `children` names. None does today
  (`resistor_preamp_bench.py` only reuses a class), so this closes the hole for
  a real preamplifier driving a comparator, or a real array loading an OTA.
- **Not uses:** sweeps, searches, scratch code, and tests that draw a block at
  other sizes to check its layout generator (`buffer_layout_test`). A sweep's
  winner becomes a target.

Uses differ by degree: the buffer's first stage drives 15.8 fF on gf180mcuD,
against the inverter's 10 fF. The parent judges whether a target's requirements
cover its use.

## A use's requirements are data

Each block gets a requirements message beside its parameters message, for what a
use requires: conditions (a load) and limits (a delay, an energy factor, an
area). Per-process textprotos hold the values, with comments that explain each
one, as the parameter files' comments do:

```proto
message InverterRequirements {
  ledare.Capacitance load = 1;   // the delay test's load
  ledare.Duration max_delay = 2;
  double max_energy_per_load_cv2 = 3;  // a cycle's energy, per load C V²
  ledare.Area max_area = 4;
}
```

- **Attributes.** `ledare_block` and `ledare_variant` take the same four, each
  keyed by process (the PDK's name): `parameters_files` and `requirements_files`
  of textproto files, and `parameters` and `requirements` of Starlark dicts,
  such as `{"w": {"um": 6}, "input_pair": "PLAIN"}`. Per process, values merge
  in order: the block's (for a variant), the file, the dict. `overrides` goes. A
  block's processes are the keys that it names; a variant's are the keys of its
  dictionaries, each one of its block's, and `{}` keeps a process as the block
  has it.

- **Dicts** reach the step that merges and checks parameters as `json.encode` on
  its command line, an action's argument, not a file format, so the rule against
  JSON files stands. The step maps each onto the message by its descriptor:
  nested dicts become messages, enum names resolve, and `{"um": 6}` becomes a
  `Length`. A misspelled or ill-typed field fails the build, naming the target,
  the process and the field's path.

- **Files** stay textproto, with comments, as most values live there and sweeps
  and agents read them. `parameters/<process>.txtpb` beside
  `requirements/<process>.txtpb` is a convention only.

- **The spec** reads `self.requirements` instead of its private constants; a
  value that a bench declaration takes (the delay's load) moves into the bench
  factory, which has `self`. Derived limits stay derived: the file holds the
  load and the energy factor.

- **Units** are typed messages (`units.proto` gains `Energy`, `Area` and
  `Angle`). **Every block has one**, possibly empty; blocks move their constants
  as they are touched.

- **A shared budget** is a `.bzl` constant. Seven specs import the SAR ADC's
  column width and stage load from `blocks/cdac/sar_adc.py`; they move into
  `blocks/cdac/requirements/sar_adc.bzl`, and each block's BUILD file puts them
  into its requirements:

  ```starlark
  load("//blocks/cdac:requirements/sar_adc.bzl", "SAR_ADC")

  ledare_block(
      name = "strongarm",
      ...
      requirements = {
          process: {"max_width": SAR_ADC[process]["column_width"]}
          for process in _PARAMETERS_FILES
      },
  )
  ```

  Each number is written once, a variant can still change it, and specs get it
  only through requirements. A block puts it in on its own processes, so that a
  process that the budget lacks is a KeyError naming it. The `.bzl` states its
  load `visibility()` for the packages of `//blocks:users`.

- **A guideline:** `.bzl` files hold data and simple composition (constants,
  small functions for shared defaults), never sizing logic, as Starlark is a
  full language. Composition is by plain functions and dicts, with nothing like
  GCL's inheritance or late binding; a wrong value shows at build time, not
  loading time, hence the error's path.

- **How a measurement is made stays code.** `ota_fast` measures the unity-gain
  frequency on the follower's loop, so it stays a block unless the OTA's spec
  measures the loop too, which it came to (commit e0559422e), when `ota_fast`
  became a variant; `ota_low_offset` measures more and draws its own layout, so
  it stays a block.

## Variants

`ledare_variant(name, block, ...)` declares a parameter set of an existing
block, in any package. In the block's own package it may set any parameter;
elsewhere, only the fields that the block exposes with
`[(ledare.variant) = true]`, which the build checks. It may set any requirement,
tighter or looser.

`ledare_block` and `ledare_variant` share one implementation. A block's `name`
becomes a rule that forwards its library (parents still import its code) and
returns `LedareBlockInfo`: the generator, spec and layout by module, the
binaries that run its code in build actions, the parameter and requirement files
per process, and the simulation schedules. A variant's `name` lists the block in
its `deps` and forwards it, as the block's forwards its library, and returns the
same provider with its own merged files. Every check is a rule that builds its
actions from the provider at analysis time, as every check of a block's does
since step 5, so a variant depends on the block's targets, never on its sources.

- **Targets.** A variant gets a block's fixed set, all known at loading time
  from its dictionaries' keys: per process, the layout, DRC, LVS, extraction,
  the spec before and after layout, symmetry, matching, the children test and
  `_gds`; once, the golden and the sweep. A variant of a block without a layout
  has only the spec before layout, the children test and the sweep, as its block
  has.
- **A variant states whether its block has a layout** (the user's decision,
  built in commit 11deeec9e, replacing commit 93dec1937's, which refused a
  variant of a block without one). Ledare accepts a block with only a schematic,
  a bench and a spec, which is useful work, though not silicon-ready. Whether a
  block has a layout decides whether the targets of the layout and the spec
  after it exist, which must be known when BUILD files load, and only the
  block's own BUILD file states it, which a variant in another package can't
  read. So a variant of a block without one states `has_layout = False` (True by
  default); its parameters and requirements, which every target of the variant
  reads, fail to build, naming the block and the fix, where that disagrees with
  the block's LedareBlockInfo, either way. It is written twice, but never wrong
  without an error; so a layout added to a block, or removed, breaks each
  variant that doesn't say so, in every package, until it does. A parent with a
  layout needs children with layouts. *Rejected:* refusing such a variant, as
  commit 93dec1937 did (a block without a layout is accepted, and its variants
  are as useful); a variant without the layout's targets, and with no checks of
  its layout, where its block has them; the layout's targets for a block without
  one, passing trivially (a DRC of nothing that passes misleads).
- **Sizes and known failures** are loading-time attributes, so a variant states
  its own `size`, `shard_count` and `known_*`. Ledare's defaults rarely need
  changing, as solver work runs in actions of its own. No reason is inherited,
  as each is a claim about sizes (the current mirror's `_DUMMIES` is false for
  `ratio1`). A known post-layout failure makes the variant's `name` fail to
  build.
- **Simulations.** A spec check's pool is a rule that builds actions from data:
  it takes as its runner the planner that the macro makes, a `py_binary` that
  depends on the block's or the variant's `name`, and reads the files and the
  schedule from the provider; a rule writes the spec test's arguments from the
  provider and the pool at analysis time, so the number of stages needn't be
  known at loading time.
- **Where.** A size point that keeps the block's requirements lives with the
  block (the current mirror's five, with
  `parameters = {"gf180mcuD": {"ratio": 1}, ...}`). A variant for one parent's
  use lives with that parent (`//blocks/buffer:inverter_x3`).

In `ledare.bzl`, `_BlockParametersInfo` becomes `LedareBlockInfo`, the macros
that format each check's arguments (`_spec_check`, `_layout`, the golden,
symmetry and matching tests) become rules that read it, and `_merged_parameters`
and `_requirements`, which merge the four attributes, put a variant's block's
built file before its own. `ledare_block` keeps its targets' names.

## Children

`children` maps each child field of the parent's parameters to a target. The
build fills those fields in, and a test checks the result.

- **Filling in.** `name_<pdk>_parameters` parses the parent's merged parameters
  without the required-field check, sets each child's field from the child's on
  the process, then checks the whole. It fails if the parent sets a child's
  field itself. It replaces `composed_parameters.py`.
- **Known failures.** `children` adds each child's `name` target to `deps`, so a
  child with a known post-layout failure still fails the parent with its reason.
- **The children test,** `name_<pdk>_children`, builds the parent's schematic
  and its benches from the complete parameters, and fails, naming the instance,
  if a module made by another block's code doesn't have the generator and
  parameters of one of the children. Nothing depends on a test, so there is no
  cycle. Each child checks its own.
- **Fields.** A child fills in one message field. A repeated field or a map
  can't be named by one label; a list of targets that the macro flattens would
  name a repeated field's elements, when a parent needs one.
- **Layouts.** A parent still draws each child in process, now only at a
  declared target's parameters, so what `name_<pdk>_gds` guarantees, a spec that
  passes after layout, holds for every placed cell.
- **Sweeps** of a parent may vary a child's fields, and report the undeclared
  instances (step 10).

## Cost

A variant of the mirror bank takes about 6400 s of simulation on both PDKs, with
its 100-sample Monte Carlo. Bazel reruns no simulation for an edit that leaves a
target's requests alike, but each target's pool simulates under its own name: a
size declared twice is simulated twice, and a change to the block reruns every
variant, as the rule promises. That is acceptable without tiers of qualification
if sizes are declared only when a parent needs them or their owner wants them
checked (the current mirror's five); the rest stay sweep points.

## Migration

0. Intents, built (commit 8d34b4767): the schematic's `Block.requirements`,
   `EffectiveRequirement` and the circuit proto's `Constraint` became
   `Block.intents`, `EffectiveIntent` and `circuit_pb2.Intent`, so that
   "requirements" means a use's and "constraint" layout's.
1. Spelled-out names, built (commit 34c0c2d0d), a mechanical rename that changed
   no behaviour: `*Params` messages became `*Parameters` (`InverterParameters`),
   `params/` became `parameters/`, `ledare_block`'s `params` (files) became
   `parameters_files`, and generated targets followed
   (`<name>_<pdk>_parameters`), in code, textproto headers and docs; so did
   `Spec.parameters`, the generators' `parameters=` and a sweep variant's
   `parameters`.
2. Requirements and the four attributes, in two parts:
   - 2a, built (commit 56e280bf9): requirements as data. `units.proto` gained
     `Energy`, `Area` and `Angle`; a block's requirements message stands beside
     its parameters message, its `requirements/<pdk>.txtpb` hold the values, and
     `ledare_block` checks each process's when built
     (`<name>_<pdk>_requirements`). The spec declares both types,
     `Spec[InverterParameters, InverterRequirements]`, and reads
     `self.requirements`; the spec runner, the symmetry test and sweeps load the
     files, and a sweep varies parameters only. The inverter, the buffer and the
     base OTA moved their limits. A block not yet moved declared
     `NoRequirements`, so that `git grep 'NoRequirements]'` listed the blocks
     still to move, until commit de3dd7b77 moved the last (decisions/specs.md,
     "What a use requires of a block is data").
   - 2b, built (commit b73b6e4a3): the `parameters` and `requirements` dicts
     mapped onto messages. `ledare_block` passes each process's dict as
     `json.encode` to the step that builds `<name>_<pdk>_parameters`
     (`ledare/merged_parameters.py`) or `_requirements`, which checks each
     value's kind and field name, then merges it over the file with
     `json_format.ParseDict`, as `overrides` merged, but `[]` empties a repeated
     field. The steps import the block's code from `<name>_code`, so a base
     block states values too, and every process key is checked against
     `ledare/pdk/pdks.bzl` when the BUILD file loads. `overrides` went; the
     current mirror's five variants, the voltage divider's `units2_2` and the
     double tail's authored sizes state theirs as dicts, with the same
     parameters as before (decisions/schematics.md, "A block sized for another
     target states its parameters as what differs from its base's").
3. The SAR ADC's budget, built (commit 8e4e9bd92): `SAR_ADC` in
   `blocks/cdac/sar_adc.bzl` holds the column width and the stage load per
   process in the requirements' dict form (`{"um": 37.575}`,
   `{"farads": 1e-12}`), which the seven blocks' BUILD files load into their
   `requirements` on their own processes; `sar_adc.py` went. Its load visibility
   and `//blocks:users` share `blocks/users.bzl`, and decisions/blocks.md has
   the guideline for such files. Each block's new requirements message has the
   field that its spec checks: `max_width` for the StrongARM, the double tail
   and the two preamplifiers, `min_width` and `stage_load` for the array, and
   `load` for the folded cascode and the Miller OTA. `units.nm_to_m` gives a
   length in meters as the double that the constant was, for a length's limit
   (`units.length_m`) and the layout's size that it is compared with
   (`Spec.layout_size`), which multiplied by 1e-9 before and moved by an ulp.
   The blocks' other conditions and limits stayed constants of their specs,
   which each message's comment said, until Commit 0778d4b5a moved them.
4. Built files, built (commit cc027680a): tests and binaries read the
   `:<name>_<pdk>_parameters` and `:<name>_<pdk>_requirements` that BUILD passes
   them. `ledare_block` makes the parameters' target on every PDK (an alias of
   the file where nothing merges over it), as 2a made the requirements';
   `built_parameters` and `built_requirements` in `ledare.bzl` pass them as
   `--parameters-file=<pdk>=$(rlocationpath ...)` and `--requirements-file=...`,
   and `ledare/built.py` reads them. The golden, explain and matching targets
   outside `ledare_block` and `dac_comparator`'s composition take the built
   parameters too. Before, block and framework tests and
   `double_tail_inspection.py` built `parameters/` runfiles paths by hand,
   reading the files, not the merged values. Replaced by commit e4696e8fe, after
   step 9.
5. `LedareBlockInfo`, and `ledare_block`'s checks as rules that read it, a kind
   of check per MR, with the same targets and goldens:
   - 5a, built (commit 7294a3f37): the provider. A block's `name`
     (`name_library` for a known post-layout failure) is a rule that forwards
     `name_code`, the block's `py_library`, and returns `LedareBlockInfo`, whose
     fields `ledare/block_info.bzl` lists. It replaces `_BlockParametersInfo`,
     as what the matching test's aspect reads; the checks' actions and results
     are as before (decisions/blocks.md, "A block's name is a rule that forwards
     its code and returns LedareBlockInfo").
   - 5b, built (commit 85a6f053f): the spec checks before and after layout.
     `name_<pdk>_simulations` (`spec_simulations` in ledare/spec/simulation.bzl)
     plans and simulates from the block's provider, its files and `simulations`
     schedule on the process, and `name_<pdk>_arguments` writes the test's
     arguments from the provider and the pool, one a line, which the test reads
     as `@<rlocation>`; the filegroups per stage that its `args` named went. The
     pool takes as its `runner` the planner that `_spec_check` makes beside each
     check, the runner as a `py_binary` with the test's dependencies, the
     block's `name` among them. The planning, merging and simulation actions are
     those of before, and the tests get the same arguments, in another order,
     from the file (decisions/netlists_and_simulation.md, "A spec check's
     simulations and arguments are rules that read the block's LedareBlockInfo,
     ...").
   - 5c, built (commit 1d42727dc): the layout and what checks it, DRC, LVS and
     extraction. `name_<pdk>_layout` (`block_layout` in
     ledare/layout/layout.bzl) draws the layout with the provider's
     `layout_generator`, from its entry point and parameter file on the process,
     and returns the layout's files as `LedareLayoutInfo`, from which the LVS,
     extraction and `_gds` rules read them; `name_<pdk>_drc_arguments` and
     `name_<pdk>_lvs_arguments` write the DRC and LVS tests' arguments, which
     ledare/signoff/symmetry/check.py reads as `@<rlocation>`. `_layout_targets`
     makes them on each process, for a block with a layout, from the block's
     `name` and what is chosen when BUILD files load: the names, the tests'
     sizes and PDK, and a known post-layout failure. The tools run with the
     arguments of before, and every GDS, netlist, extraction and report is as
     before (decisions/verification.md, "A block's layout, LVS and extraction
     are rules that read its LedareBlockInfo, ...").
   - 5d, built (commit 93dec1937): the symmetry, matching and golden tests, and
     the sweep. The symmetry test's pool, `name_<pdk>_symmetry_simulations`
     (`symmetry_simulations` in ledare/spec/simulation.bzl), plans the
     calibration from the block's provider and the layout's (its circuit and
     process) and extraction, with its own planner, which it takes as 5b's pools
     take theirs; `name_<pdk>_symmetry_arguments` and
     `name_<pdk>_matching_arguments` write the tests' arguments, the
     `known_mismatches` entries that each reads among them, one a line, and the
     matching test's blocks known as drawn by their own tests, which
     `_matching_tested` wrote in a file of its own. `layout_golden_test`'s
     `<test>_arguments` and `name_sweep_arguments` read the layout generator and
     the built files from the provider, so the size variants of
     `framework_tests` read their blocks' too. The tests get the arguments of
     before, and every report is as before (decisions/verification.md, "The
     symmetry and matching tests' simulations and arguments are rules ...", and
     decisions/layout_library.md, "A golden test reads the layout generator and
     the parameters from the block's target"). Step 5 is complete:
     `_block_checks` makes every check of a block, and its sweep, from the
     block's target and what BUILD files choose, and `ledare_block` keeps only
     its code, the binaries that run it, its built files, `name` itself and the
     target that fails to build in its place for a known post-layout failure,
     and the purity test of its sources (decisions/blocks.md, "`ledare_block`
     states a block's loading-time facts, and makes its checks from its
     target").
6. `children`, the filling in and the children test, built (commit 01b85c00b).
   `ledare_block`'s `children` maps each child field of the parent's parameters
   to the child's target, and its LedareBlockInfo names the children, with their
   labels, generators and built parameter files. `name_<pdk>_parameters` is then
   `_block_parameters`, a rule that reads each child's built parameters on the
   process from its LedareBlockInfo, or a block's children from the block's (for
   a variant), and has the merger fill them in over the parent's file and
   values, which fails if those set a child's field; the children are among
   `name_code`'s dependencies. Every block's `name_<pdk>_children`
   (ledare/children.py) builds the schematic, the spec's benches and its
   operating point, and fails, naming the instance, for another block's module
   at parameters that no child has: a child's generator first, then the block's
   own, then the declared generators and sources of the blocks that it depends
   on, which an aspect gathers. The buffer listed its tests in
   `known_undeclared_instances` until step 8. A child fills in one message; no
   parent has a repeated child field. `dac_comparator` became a `ledare_block`
   that names the array's and the StrongARM's targets, and
   `composed_parameters.py` went. It has no spec yet, so it was marked work in
   progress (`work_in_progress`), which let a block omit `spec`, until a block's
   spec became optional without it (commit 4e04a0f00): it has no spec checks,
   requirements or sweep, but every other check, and no other block can use it
   until it has a spec. Its hand-written check test gave way to the block's DRC,
   LVS and symmetry tests, but for the tests of its placement's own rules, and
   its parameters, layout, LVS, symmetry report and golden are as before, as are
   those of `mismatched_parent`, the matching test's fixture, which names its
   child too (decisions/schematics.md, "A parent names its children's targets;
   the build fills in their fields, and a test checks the instances", and
   decisions/specs.md, "A block may lack a spec; ...").
7. `ledare_variant` and `(ledare.variant)`, built (commit 856dd8259). A
   variant's `name` is `_block`, the rule of a block's `name`, with the block's
   target in its `deps`, which it forwards; it returns LedareBlockInfo with the
   block's entry points, binaries and children and the variant's own label,
   processes, files and known mismatches. `_block_parameters`, given the block,
   builds the variant's parameters with the block's merger: per process, the
   block's built file, then the variant's file, merged as a sweep's variant
   merges (`parameters.replaced`), then its dict, then the block's children's
   fields, filled in again, which the variant may not set;
   `_variant_requirements` builds its requirements alike, with the block's
   checker. Outside the package of the block whose parameters message it is, its
   `owner` in LedareBlockInfo (also for a variant of a variant), a variant may
   set only the fields that the block exposes with `[(ledare.variant) = true]`,
   an option of ledare/parameters.proto, which the merger checks, naming the
   field and the exposed ones; a oneof's members are exposed alike. The fields
   that blocks expose are their public API, for the user to decide on: this step
   proposed the inverter's `wn`, `wp` and `l`, for step 8's buffer, and the
   inverter exposes `wn` and `wp`, which the buffer's second stage sets, but not
   `l`, which no variant in another package sets (decided after step 10).
   `_block_checks` makes a variant's checks, a block's with a layout; a variant
   of a block without one failed to build at its parameters (`check_layout`),
   until a variant could state `has_layout = False` (commit 11deeec9e;
   "Variants", above), and one on a process that the block lacks and one of a
   block without a spec (commit 4e04a0f00) still do. A variant states its own
   size, shards and known failures, and takes its block's schedules unless it
   states its own. The current mirror's five variants and the voltage divider's
   `units2_2` are `ledare_variant`s, with the same targets but for their code,
   binaries and purity tests, and the same parameters (message bodies), goldens
   and results; `ota_fast` stayed a block, as its spec measured the loop, until
   commit e0559422e (decisions/schematics.md, "A block at other sizes, or for
   another use, is a variant of it; ..." and "A variant states its parameters as
   what differs from its block's, ..."; decisions/blocks.md, "A variant is made
   from its block's target, ...").
8. The buffer: `inverter_x3` and `children`, built (commit e9ad4d269). The
   buffer declares `inverter_x3`, a `ledare_variant` of the inverter in its
   package at the second stage's widths, which the inverter exposes to a variant
   outside its package, as the merger checks. Its requirements are the buffer's
   use of it: the buffer's 100 fF load, which the buffer and the variant both
   put into their `requirements` from `_LOAD` in the buffer's BUILD file, so
   that it is written once; and in `requirements/inverter_x3/<pdk>.txtpb`, a
   delay a quarter over what it takes alone at that load, the inverter's energy
   budget, twice the load's C V², at that load, and its cell's area with a
   quarter more. (Until the delay limits were set from what the cells took,
   after step 10, it took the buffer's delay limit, and both took the load and
   the limit from a `.bzl` file.) It passes its whole suite (its margins are in
   the buffer's README, "Its stages"). The buffer names its stages,
   `{"first": "//blocks/inverter", "second": ":inverter_x3"}`, with its
   judgement beside them that the inverter's requirements cover the first
   stage's use, at 15.8 fF on gf180mcuD, where it meets the inverter's energy
   budget, and its delay limit scaled to that load (decisions/blocks.md, "Every
   use of a block depends on a declared target, ...", and decisions/specs.md, "A
   delay limit that no use gives is what the block took ..."). The buffer has no
   parameter files, and its children tests run in `//...`.
   `known_undeclared_instances`, which only the buffer used, went: an undeclared
   instance has no `known_*` exemption, as declaring a variant is the fix. A
   `.bzl` file of blocks' values lives in the `requirements/` directory of the
   block whose use it states, so step 3's moved to
   `blocks/cdac/requirements/sar_adc.bzl`. Labels name what is measured, not a
   requirement's value, as a variant measures at its own: the inverter's
   `delay_10ff` became `delay`, and the buffer's `rising_delay_100ff` and
   `falling_delay_100ff` became `rising_delay` and `falling_delay`, which
   changes their reports by those labels only. The buffer's parameters and
   requirements (message bodies), GDS and netlists are as before;
   `buffer_layout_test` still draws the stages' join range at sizes that no
   target declares, which aren't uses.
9. The matching test: a placed cell that no test of its own draws can now only
   be the parent's own module, built (commit 8826d86b7). The matching test
   fails, naming the instance and whose code made its module, for a cell placed,
   in the cell or in a cell of the parent's own code, that another block's code
   made and that isn't one that a block's own test draws (`untested` in the
   MatchingReport), whatever `known_mismatches` lists; inside a cell that a
   block's own test draws, that test looks. It tells another block's code as the
   children test does, from the same `--other` arguments, which
   `_other_arguments` in ledare.bzl writes for both tests, by `whose` in
   ledare/child.py, which both use. Cells of the parent's own code are measured
   as before, their shortfalls the parent's, and the cells that blocks' own
   tests draw are found at any depth. Sweeps, which call `matching.report`
   without the tested cells and without whose code the modules are, keep
   reporting, every shortfall the parent's. Every block's matching report is as
   before, and every cell of another block's code that a block places is drawn
   by its own tests (decisions/verification.md, "A cell placed that another
   block's code made is one that a test of its own draws, ...", and
   decisions/layout_library.md, "A block's layout is made in the process that
   needs it, ...", whose reason narrows to sweeps and tests).

After step 9, built (commit e4696e8fe): tests and binaries get a block's built
parameters and requirements from its parameters library, `:<name>_parameters`,
which `ledare_block` and `ledare_variant` make, a testonly module typed by the
block's generator and spec with the files in its runfiles, in place of step 4's
arguments: `built_parameters`, `built_requirements`, their
`--parameters-file=<pdk>=...` and `--requirements-file=...`, and
`ledare/built.py` went, and every test reads the same values as before
(decisions/blocks.md, "A test or binary reads a block's parameters and
requirements from its parameters library, ..."). `layout_golden_test`,
`picture_explain(_test)` and the new `layout_matching_test` take a library's
label, and `parameters_library` builds the double tail's authored sizes.

10. Sweeps report the undeclared instances, built (commit 5d14e4c75): a variant
    that changes a child's field places a cell that no target declares, which
    the sweep's report names, as the children test would, so that a winner that
    needs one becomes a variant of the child. `name_sweep_arguments` writes each
    process's children, `--child=<pdk>=<field>|...`, and, from the
    `_depended_on` aspect, the other blocks that the block depends on,
    `--other`, as the children test's arguments have them. The sweep builds each
    variant's schematic and the benches of all its spec's tests, and classifies
    their modules with `undeclared` in ledare/children.py, the children test's
    classification, which `misplaced` words for the test; it names each module
    that the test would fail for in the variant's `undeclared`
    (`UndeclaredInstance` in sweep.proto): its first instance, how many more,
    the generator that made it, the nearest child, the one whose field the
    variant changed where that holds the module's parameters, else the one whose
    parameters differ in the fewest fields, and how their parameters differ. If
    the benches can't be built at the variant's parameters, `undeclared_error`
    says why. The table gains a column `undeclared` when a variant has any, and
    lists them after it, in the children test's words (`wording`), with what a
    winner that needs one does. The variant is checked all the same, and the
    sweep doesn't fail for it. Swept before and after, the reports of the
    inverter's and the resistor preamplifier's variants, without children, and
    of the buffer's variants at its stages' own sizes and with its first stage
    at `inverter_x3`'s, are alike byte for byte, and the buffer's with a wider
    second stage differs only by its `undeclared` entry (sweeps.md, "Children";
    decisions/schematics.md, "A parent names its children's targets, ...").

After step 10, built (commit de3dd7b77): the last seven blocks that declared
`NoRequirements` moved their limits into requirements, the current mirror, the
RC filter, the voltage divider, the mirror bank, the current DAC, `ota_fast` and
`ota_low_offset`, each with a message of its own and files whose comments say
where each value comes from. Every spec report is as before but for three limits
that moved by an ulp, where `1.25 * x` or `1.1 * x` isn't the double of the
product written. `ota_fast` stayed a block, until the base OTA's spec measured
the loop and one span of input for both, and so does `ota_low_offset`, with its
own tests and layout. No block declares `NoRequirements`, which stays for
Ledare's fixtures (decisions/specs.md, "What a use requires of a block is
data").

Then, built (commit e0559422e): the OTA's spec reads the unity-gain frequency
and the phase margin from the follower's own loop, as `ota_fast`'s did, and
measures the output range over 200 mV of input either way in steps of 0.1 mV, so
that `ota_fast` is a `ledare_variant` of `ota`, with an `OtaRequirements` of its
own, and its spec and `OtaFastRequirements` went (decisions/blocks.md, "ota_fast
is a variant of the OTA; ota_low_offset is a block of its own"). The OTA's
verdicts are as before: its loop has 2.4 to 7.0 % less bandwidth than its
open-loop bench and 1.1 to 3.8° more phase margin, and its output range moves by
at most 5 nV. `ota_fast`'s reports are as before but for its output range, which
the finer steps move by up to 7 mV. The low-offset OTA's spec reads the loop
too, so that the family measures alike: its loop has 0.9 to 1.1 % (gf180mcuD)
and 7.6 to 8.5 % (sky130A) less bandwidth than its open-loop bench and 0.4 to
6.3° more phase margin, and its verdicts are as before; the follower's open-loop
bench gives the open-loop gain at DC only.

Then, built (commit 0778d4b5a): the seven blocks around the SAR ADC's capacitor
array, which had moved only its budget, moved the rest of their conditions and
limits, so that every block with a spec keeps its limits in its requirements.
What the converter states about each role that two or more of them fill, on
every process, joined the column width and the stage load in `SAR_ADC`: the
comparator's clock, load, DAC, smallest input, time to decide it and offset, of
which the preamplifiers read the clock, the input and the offset; the
preamplifier's load, gain, outputs' common mode, large input, share of the
comparator's offset and other offsets; and the stage's resolution, settling
time, capacitors, full scale, offset as fractions of it and phase margin. Each
block's own costs and regression guards are in its files, whose comments say
where each value comes from. Derived limits stay derived (the stage's least gain
and unity-gain frequency, the preamplifiers' bandwidth and offset, the double
tail's kickback), and a block's own split of a use's budget stays in its spec.
Every spec report is as before but for two limits that moved by an ulp, where
`1.25 * x` isn't the double of the product written (decisions/specs.md, "What a
use requires of a block is data").

## Decisions this changes

- **decisions.md, "A block's parameters contain the parameters of the blocks
  inside it"**, and "Blocks of blocks" in concepts.md and writing_a_block.md:
  the children test forbids "or the generator computes them", and filling in
  adopts what the entry rejected, "pointing at the inner block's own parameter
  files", in the build.
- **"A block sized for another target is another block"** (decisions.md,
  schematics.md): such a target is a variant with its own requirements, and a
  block of its own only where its measurements or layout differ.
- **schematics.md, "… states its parameters as what differs from its base's"**:
  the four attributes replace `overrides`; outside the block's package, only
  exposed parameters.
- **specs.md, "Every block's spec bounds its power, and its area once it has a
  layout …"**: the limits move to requirement files; concepts.md's table of a
  block's parts gains them. Step 6 let a block marked work in progress lack a
  spec; since commit 4e04a0f00 any block may ("A block may lack a spec; ...").
- **layout_library.md, "A block's layout is made in the process that needs it,
  not read from its GDS"**: its reason narrows to sweeps and tests.
- **verification.md, "A placed block's groups are measured in the parent, …"**,
  and its passages in layout.md and writing_a_block.md: step 9.
- **blocks.md, "All blocks"**, gets the rule and the guideline for `.bzl` files,
  and decisions.md their summary, replacing the deferred "Running an inner
  block's spec at the sizes a parent gives it".

## Rejected

- **A qualified parameter grid, as for a pcell.** Most points would be sizes
  that nobody uses, at a whole suite each (a 3 × 3 × 3 grid of the mirror bank:
  48 hours of simulation), and nothing between the points is checked, where
  results change in steps.
- **Composition as it is, with unqualified child parameters.** No test of the
  child draws the cell placed, and the parent's spec checks the parent's
  conditions, not the child's.
- **Spec subclasses for another use**: subclasses of a class with state are
  fragile. **Per-block variant macros, or a struct of the block's arguments**:
  boilerplate in every block, and a package naming another package's sources.
- **Other ways to pass a child's parameters.** Without the children's fields,
  every composing generator changes and a sweep can't vary a child; restated in
  the parent's file, they are written twice.
- **`proto.encode_text` on structs**: neither runs in BUILD files, it quotes
  enum names, which the parser refuses, and it encodes nested dicts as maps.
  **Inline textproto strings**: they don't compose, and Starlark doesn't check
  them.
- **A budget target** filled into requirements: more machinery for the same
  result. **Copies of the budget**, kept alike by a test: each number written
  seven times.

## Open questions

None.
