# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""LedareBlockInfo: what a block's checks are built from.

A block's `name` target, which `ledare_block` makes, returns it beside the
block's code (decisions/blocks.md, "A block's name is a rule that forwards
its code and returns LedareBlockInfo"). It is in a file of its own so that
the rules of Ledare's other packages, such as ledare/spec/simulation.bzl
and ledare/layout/layout.bzl, which ledare.bzl loads, can read it too.
"""

# Ledare's rules read it; blocks use the macros that make it.
visibility(["//ledare/..."])

# The binaries that plan the spec's and the symmetry test's simulations
# aren't fields of LedareBlockInfo: each depends on the block's
# `name_schematic`, a target rather than its sources, and is testonly, and
# the check's pool takes it as its runner (`spec_simulations` and
# `symmetry_simulations` in ledare/spec/simulation.bzl; decisions/blocks.md).
#
# The block's code isn't a field: a rule that reads this reads PyInfo and
# DefaultInfo from the same target, and a variant lists the block in its
# `deps` and forwards it, as `name` forwards `name_code`. A variant's
# `name` (ledare_variant) returns its block's entry points and children,
# with its own label, processes, files, listings and schedules.
LedareBlockInfo = provider(
    doc = """What a block's checks are built from: the entry points of its
code, its built binary parameters and requirements (`.binpb`) on each
process, and what its checks are told of it.

A rule that reads it builds a check's actions at analysis time, as
`spec_simulations`, `block_layout` and `symmetry_simulations` do from the
block's `name`, and the rules of ledare.bzl that build the checks' reports
and write their tests' arguments, `_matching_report` also for the blocks
that a layout places, through the `_depended_on` aspect. None of its files
reach the runfiles of what depends on the block.
""",
    fields = {
        "block": """The block's label, as its checks name it in their
reports and arguments (`--block`), e.g. "//blocks/inverter:inverter":
the block's `name`, also where that target is the one that fails to build
for an unfinished block, or for a block without a spec, and this
comes from `name_library`. A
variant's is its own, e.g. "//blocks/buffer:inverter_x3".""",
        "children": """Dict from a field of the block's parameters to
the child that fills it in, for a parent (`ledare_block`'s `children`): a
struct of the child's `info`, its own LedareBlockInfo, whole, from which
each rule reads what it needs (its `block`, its `generator` file and its
`parameters_files`, from which the children test and a variant's
parameters are built; its use, `spec`, `requirements_files`, `layout` and
`electromigration_opt_out`, which the children test reads (`cooler`); its
`exceptions`, which the parent's electromigration test reads, its report
action, the children alone, which say whose cells hold its wires; its own
`children`, alike); and the four things that aren't the provider's:
`cells`, a dict from each of the child's processes to the File of the
cells that the child's layout action drew there, which the parent's layout
action places (from the child's `name_<pdk>_gds`), for a parent with a
layout, else empty; `physical_interfaces`, a dict from each of the child's processes to the File of
its validated published PhysicalInterface there (having the exact same PDK keys
as `cells`, empty for a block without a layout); `interface_identities`, a dict
from each of the child's processes to the File of its producer-generated
ExpectedInterfaceIdentity there (having the exact same PDK keys as `cells` and
`physical_interfaces`);
`circuits`, a dict from each of the child's processes to the File of its
circuit from its schematic there, which the front end's action of the
parent's schematic file reads (from the child's
`name_<pdk>_schematic_circuit`); and `symbols`, a dict from each of the
child's processes to the File of its schematic symbol
(`name_<pdk>_symbol.binpb`) (never its `scene`). Empty for a block that
names no children; a variant's are its block's, with its own in place of
some (`ledare_variant`'s `children`).""",
        "diagram": """For a block whose layout is its stick diagram
(`ledare_block`'s `layout`, a `.stk` file), a struct of what draws it:
`file`, the diagram; `descriptors`, the descriptor set of the protos of the
block's code, which types its formulas (`name_parameters_descriptors`);
`pdks`, the block's processes, as a tuple; `block`, the block's label;
`subcell_depth`, the levels of its subcells (`ledare_block`'s
`subcell_depth`, 1 where a subcell calls none), whose chains its layout
targets declare (ledare/layout/layout.bzl, `_stick_actions`); and
`declarations`, `expand` and `pdk_descriptors`, the Files of Stick's
`exec_program` wrappers (whose backing Rust binaries build in `cfg = "exec"`)
and pdk.proto's descriptor set, in the configuration of the tools that draw it
in their process (ledare/ledare.bzl, `_drawer_reference`).
`block_layout` draws it in its own actions. None for a block whose layout
is Python's, or that has none; a variant's is its block's.""",
        "effective_inputs": """Dict from process to the extracted binary
reason-free `EffectiveInputs` File (`name_exceptions_extract`): every estimate
that the target declines there, every figure that it overrides (both scalar
and named multi-figure), its transient figures, and every check key that it
opts out of (including checks following another via `opt_out_follows`). Every
target has them on every process, written as 0-byte empty `EffectiveInputs`
proto3 files at the same paths when it states none or names no `exceptions`
file (so gaining a first `exceptions` file that changes no effective inputs
changes neither path nor bytes). For a variant with `inherit_estimates`, this
is its block's `inheritable_effective_inputs` filtered to the variant's
`processes` (never inheriting `unchecked` opt-outs), overlaid by a sweep's own
declines and overrides (`<sweep>_estimates`) for a sweep's variant. None of its
files reach the runfiles of what depends on the block.""",
        "electromigration_opt_out": """For a target with an `exceptions` file,
the extracted `CheckExceptions` File holding only whether `electromigration`
opts out (no items or reason), which the children test reads so edits to
electromigration shortfalls or reasons don't invalidate it; None for a
target without an `exceptions` file.""",
        "estimate_reasons": """Dict from process to dict from a reader of
`ESTIMATE_REASON_READERS` (ledare/listing.bzl) to the extracted binary
`EstimateReasons` File (`name_exceptions_extract`): what the target takes
of the estimates that the reader reads there, each decline and override of
its exceptions file (`estimate_decline`, `estimate_override`) with why, and
of a check's figures its own figures, which the spec tests, the checks'
tests, the qualification and sign-off tables and the sign-off view's
manual data action (`name_<pdk>_signoff_data`) read. Empty for a target
without an `exceptions` file; a variant's are its own, or its block's where
it inherits them (`inherit_estimates`), with a sweep's own over them, of a
sweep's variant. None of its files reach the runfiles of what depends on
the block.""",
        "estimates": """Dict from process to dict from a kind of
`ESTIMATE_KINDS` (ledare/listing.bzl), `mismatch`, `stress` or `planned`,
to the extracted binary `TakenEstimates` File (`name_exceptions_extract`):
the names of Ledare's estimates of that kind that the target declines
there and its own figures in place of others', without reasons, which the
spec checks' planning, the symmetry check's pool and readings, the block's
own answers files of the pool's programs and of the electromigration
report (`_planned_answers` in ledare.bzl), and the sweep read. Every
target has them on every process, empty files where it takes none or has
no `exceptions` file, at the same paths, so that a simulation's inputs
don't change when a target gains its first exceptions file. A variant's
are its own, or its block's where it inherits them (`inherit_estimates`),
with a sweep's own over them, of a sweep's variant (`<sweep>_estimates`).
None of its files reach the runfiles of what depends on the block.""",
        "exceptions": """Dict from process to dict from check key to the
extracted binary `CheckExceptions` File (`name_exceptions_extract`), for a target
with an `exceptions` file; empty otherwise. None of its files reach the
runfiles of what depends on the block.""",
        "generator": """The File of the block's generator file,
`name_generator.binpb` (`name_library_generator.binpb` for a block that
isn't finished), a binary `ledare.SchematicGenerator` (ledare/block.proto)
that the block's rule writes from its schematic file (`script`), a flat
table of its generator's record and its children's, at any depth: what
the framework's programs that build the
block's schematic take by its path (`--generator`, a child's in `--child`
and another block's in `--other`), each action declaring the files that it
names as inputs, and the drawers through a layout's reference
(ledare/block.py, `load_generator`). A variant's is its block's.""",
        "generator_identity": """The File of what the block's generator is
one of, `name_generator_identity.binpb` beside its generator file, a binary
`ledare.GeneratorIdentity` (ledare/block.proto) that the block's rule writes
from the generator file (`generator_identity_action` in
ledare/schematic/procedural/script.bzl): its table with each record's
identity alone, the package of the block whose rule wrote it, its schematic
file, its parameters message's full name and its children, which
ledare/block.py makes one object of. Two blocks of one package on one
file, of one message and children, have one in one set of bytes, though
their generator files differ; the pool's readings compare children by its
bytes, an input of theirs that no edit of a schematic's text changes. A
variant's is its block's.""",
        "guideline_files": """Dict from process to the extracted binary
`GuidelineDeclines` File (`name_exceptions_extract`), for a target with an
`exceptions` file; empty otherwise. None of its files reach the runfiles
of what depends on the block.""",
        "inheritable_effective_inputs": """Dict from process to the extracted
binary reason-free `EffectiveInputs` File identical to `effective_inputs`
except `unchecked` is always empty: what a `ledare_variant(inherit_estimates =
True)` or a sweep inherits from its base block (filtered to the variant's
`processes`) so `unchecked` opt-outs are never inherited. Every target has them
on every process, written as 0-byte empty `EffectiveInputs` proto3 files at the
same paths when it states none or names no `exceptions` file. None of its files
reach the runfiles of what depends on the block.""",
        "interface_declarations": """Dict from process to an authored binary
`PhysicalInterface` declarations override File (`interface_declarations`), or
empty dict when the layout's own `interface(...)` declaration is used directly.
A laid-out variant inherits its base block's `interface_declarations` (filtered
to the variant's processes) unless it overrides a process in its own
`interface_declarations`.""",
        "label": """The repository-qualified Label of this block or variant
(`Label("@@%s%s" % (ctx.label.repo_name, ctx.attr.block))`), uniquely
identifying it across repositories: unlike `block`, which omits the repository
for reports, and unlike `owner`, which variants share with their base block.""",
        "layout": """The block's layout: for a block drawn from its stick
diagram, the diagram's short path, "blocks/mirror_bank/mirror_bank.stk",
with `diagram` set; for one drawn from its procedural layout, the
script's short path, with `layout_script` set; or None for a block
without a layout, and for a variant without one (`ledare_variant`'s
`layout = False`), of a block with one or without, whose `diagram`,
`layout_script` and `layout_edit` are None too. A tool that draws it in its
process gets the reference that `_drawer_reference` (ledare/ledare.bzl)
makes of either.""",
        "layout_edit": """For one of Ledare's fixtures, which is
`testonly`, the FilesToRunProvider of its own `testonly` program that edits
what its layout actions drew, the cells, the drawn GDS and the golden's
Drawing, before the fill and every check read them (`ledare_block`'s
`layout_edit`), in the exec configuration, which `block_layout` runs
(ledare/layout/layout.bzl); None for every other block. A variant takes
its block's.""",
        "layout_script": """For a block whose layout is its procedural
layout (`ledare_block`'s `layout`, a `.stk.star` file), a struct of what draws
it: `file`, the script; `descriptors`, the descriptor set of the protos of
the block's code, by which its parameters are read
(`name_parameters_descriptors`); `pdks`, the block's processes, as a
tuple; `block`, the block's label; `subcell_depth`, the levels of its
subcells, as a diagram's, whose chains its layout targets declare
(ledare/layout/layout.bzl, `_script_actions`); and `host`, the File of the
host's program, `script_layout`, in the configuration of the tools that
draw it in their process (ledare/ledare.bzl, `_drawer_reference`).
`block_layout` draws it in its own actions. None for a block whose layout
is a stick diagram or Python's, or that has none; a variant's is its
block's.""",
        "owner": """The Label of the block whose code and parameters
message these are, in the repository that declares it: a block's own, of
its `block` in its target's repository, and a variant's block's `owner`,
also for a variant of a variant. Whether a variant is in its owner's
package (`exposed_by`) decides which fields it may set, and a target of
the same owner's code is no other block's to the children test.""",
        "parameters_files": """Dict from process to the deterministic binary
proto File (`.binpb`) of the block's parameters there, as every target of the
block uses them (`name_<pdk>_parameters`): built by
`//ledare/params:merge_parameters` from its parameter file, which may be one
that `ledare_values` wrote, with a parent's children's filled in. Keyed in the
order of `processes`.""",
        "pdks": """Dict from each of the block's processes (short PDK name) to
its `PdkInfo` (ledare/pdk.bzl), forwarded from its facts (`name_facts`).""",
        "pex": """How much of its extracted wiring its simulations after
layout have, its spec check's and its sign-off checks', its `pex` or the default (`pex_of` in
ledare/block_attributes.bzl): "full", "reduced",
"aggressively_reduced" or "capacitance_only", or "none" of a target without a layout.""",
        "pex_overrides": """Dict from the text of a block's Label below this
target to how much of that block's extracted wiring this target's simulations
have, its `pex_overrides` (`checked_pex_overrides`); empty of a target that
states none, which every target with a layout is.""",
        "process": """The compiled binary `ledare.spec.ProcessGradients`
File (`.binpb`) of the gradients across the die that every spec assumes
(its verification's `process`), or None. A variant's is its block's, or
its own verification's (`ledare_variant`'s `verification`).""",
        "processes": """The block's processes, the PDK names that its
parameters and requirements are keyed by, in the order of
`parameters_files`, then `processes` (a variant's: `parameters_files`,
`requirements_files`, then `processes`).""",
        "requirements_files": """Dict from process to the deterministic binary
proto File (`.binpb`) of the block's requirements there, built and checked
against the spec's requirements message by `//ledare/params:merge_parameters`
(`name_<pdk>_requirements`). Keyed in the order of `processes`; empty for a
block without a spec, which has no requirements.""",
        "script": """The block's schematic file (`ledare_block`'s `schematic`,
a script, `.schi.star`, or a drawn schematic, `.schi`): a struct of `file`,
the file; `descriptors`, the descriptor set of the protos of the block's
`deps` and children, by which its parameters are read
(`name_parameters_descriptors`); and `parameters_message`, the full name of its
parameters message; from which `name_<pdk>_schematic_circuit` makes the
actions of its front end, its extension's, and of the finish
(ledare/schematic/procedural/script.bzl). Always set; a variant's is its
block's.""",
        "simulations": """The spec checks' schedule, a struct of `stages`,
`ledare_block`'s `simulation_stages` (a variant's, or its block's where it
states none), by which each spec check's pool (`spec_simulations`) plans and
simulates.""",
        "spec": """The spec's class, "module:Class" as `generator`, a spec of
data's, "ledare.spec.data_spec:<path>", `<path>` its hooks' file's in the
runfiles (`spec_file`), which a program that has the file in its runfiles
imports as a spec's class (ledare/spec/data_spec.py); or None for a block
without a spec, which has no spec checks. A variant's is its block's, or
its own verification's (`ledare_variant`'s `verification`), as are
`spec_data`, `spec_file`, `spec_libraries` and `process`.""",
        "spec_data": """The block's spec as data, its verification's bench,
spec and the files that read them, a LedareSpecDataInfo
(ledare/spec/runner/runner.bzl),
whose checks the runner plans, simulates and reports
(ledare/spec/simulation.bzl and report.bzl), and whose `file`, the whole
spec's, the sweep imports, as it runs the spec's tests; or None for a
block without a spec. A variant's is its block's.""",
        "spec_file": """Of a spec of data, the File of its hooks, its
verification's `name_hooks_spec` (`hooks_spec` of
ledare/spec/runner/runner.bzl), which
`spec` names, and which no runfiles of the block's code carry: a rule
whose program reads the spec gives it the file, as an input of its action,
as sign-off's Rust programs take it (`--spec-file`, `signoff_block_files`
in ledare/spec/simulation.bzl), or in its runfiles. None for a block
without a spec. A variant's is its block's.""",
        "spec_libraries": """Of a spec of data, the target of the libraries
that import it as a spec's class, //ledare/spec:data_spec (its
verification's `name_spec_deps`), which the block's code doesn't carry,
so that an edit of what they link, the format's crate among it, reruns no
program that doesn't read the spec; the programs that read it depend on
them through `_block_libraries` of ledare.bzl. None for a block without a
spec. A variant's is its block's.""",
        "spec_pdks": """Sorted tuple of PDK short names configured on the target
that supplied the spec (`pdks` keys of the block or variant that stated
`verification`; inherited from `base.spec_pdks` when a variant inherits its
base's spec). Empty for a block without a spec. Used to validate
`after_layout(pdks = [...])` names so a single-PDK variant inheriting a
multi-PDK spec does not fail on the excluded PDK.""",
        "sweep": """Of a variant that a `ledare_sweep` made, the sweep's label,
its repository's name included, as `str` of a Label gives it, e.g.
"@@//scratch/sweeps/inverter:widths"; "" for every other block and
variant. Only `ledare_sweep` sets it, through a private constructor of
ledare.bzl, and every edge that builds a block on another checks it: such a
variant is a child only of a variant of the same sweep and no variant's block.
Every target of it is `testonly`, which Bazel refuses to every target that
isn't, a block's code among them (decisions/blocks.md, "A sweep's targets are
`testonly`, ...").""",
        "symmetry_simulations": """The symmetry test's schedule, a struct of
`stages` as `simulations`, Ledare's own.""",
        "transient_figures_files": """Dict from process to the extracted binary
`TransientFigures` File (`name_exceptions_extract`), for a target with an
`exceptions` file; empty otherwise; a variant's block's where it inherits
its estimates (`inherit_estimates`). Reaches the voltage test, the block's
sweep, the sign-off table and the sign-off view's manual data action
(`name_<pdk>_signoff_data`) alone, never the voltage check's action. None of
its files reach the runfiles of what depends on the block.""",
        "unsimulated": """Dict from a kind of simulation that the spec
checks leave out, `monte_carlo` or `gradients` (`UNSIMULATED` in
ledare/listing.bzl), to why, as `ledare_block`'s and `ledare_variant`'s
`unsimulated` states it, the same on every process: the checks' actions,
before layout and after it, run none of the spec's tests that declare a
measurement of that kind, nor plan their simulations, getting the kinds alone
(the runner's `--unsimulated`, ledare/spec/simulation.bzl and
report.bzl), and the sign-off and qualification tables say why. Empty for
none; a variant's is its own.""",
    },
)

LedareBlockUnderTestFilesInfo = provider(
    doc = """A block's or variant's `BlockUnderTest` files by process, and its
effective children's, gathered by `name_block_under_test_files` from its spec
checks' pools (`RunnerPoolInfo.unspliced_block_under_test`) for parents that
simulate a child in a stated form (decisions/specs.md, "A block's `BlockUnderTest` files
reach its parents through `name_block_under_test_files`, ...").

Returned by a `testonly`, `manual` target with the block's visibility, as
`name_cells` has. Depending on it reads only `RunnerPoolInfo.unspliced_block_under_test`
— the file written by each pool's first action (`LedareBlockUnderTest`) — so
building it or reading a child's file from a parent's pool executes none of the
child's simulations, compiles or runner plans.""",
    fields = {
        "block": """The block's label, as its LedareBlockInfo's `block`, e.g.
"//blocks/inverter:inverter".""",
        "children": """Dict from each field of this target's effective children
(for a variant, its block's with its own `children` in their places, in
`LedareBlockInfo.children` order) to that child's
`LedareBlockUnderTestFilesInfo`.""",
        "declarations": """Dict from each process in `schematic` to the File of
the declarations of its schematic's parts, which say which child each instance
is (`LedareCircuitInfo.declarations`), or None of a schematic without them.""",
        "extracted": """Dict from each process in `processes` on which this
target has a post-layout spec check (both a spec and a layout) to the File of
that check's `BlockUnderTest` of the full extraction, before a reduction by its
`pex` (`RunnerPoolInfo.unspliced_block_under_test` of
`name_<pdk>_postlayout_simulations`), in `processes` order; empty for a target
without a layout or without a spec.""",
        "has_layout": "Whether this target has a layout (`bool(info.layout)`).",
        "has_spec": "Whether this target has a spec (`bool(info.spec)`).",
        "label": """The repository-qualified Label of this block or variant, as
its LedareBlockInfo's `label`.""",
        "processes": """The target's processes, in the order of its
`LedareBlockInfo.processes`.""",
        "schematic": """Dict from each process in `processes` on which this
target has a pre-layout spec check (a spec) to the File of that check's
`BlockUnderTest` of its schematic alone, whatever its own `pex_overrides` give
its check (`RunnerPoolInfo.unspliced_block_under_test` of
`name_<pdk>_simulations`), in `processes` order; empty for a target without a
spec.""",
    },
)

LedareChildBaselinesInfo = provider(
    doc = """A block's or variant's per-PDK sign-off baseline inputs and its
effective children's, gathered by `name_<pdk>_child_baselines` for parents'
sign-off tests, sign-off tables, sign-off views, and whole-hierarchy tree
sign-off tests (`name_<pdk>_signoff_tree`).

Returned by a `testonly`, `manual` target with the block's visibility, as
`name_cells` and `name_block_under_test_files` have. A layoutless target has
`has_layout = False` and `reports = None` (layoutless children give no
inheritance baseline to parents), while still carrying its own circuit-only
sign-off `arguments` and effective `children` for `_signoff_tree`.""",
    fields = {
        "arguments": """Struct of `file` (the `.args` File of
`name_<pdk>_signoff_arguments` when `has_layout`, or
`name_<pdk>_circuit_signoff_arguments` otherwise) and `runfiles` (its
`DefaultInfo.default_runfiles`), read by `name_<pdk>_signoff_tree`.""",
        "block": """The block's label, as its LedareBlockInfo's `block`, e.g.
"//blocks/inverter:inverter".""",
        "children": """Dict from each field of this target's effective children
(for a variant, its block's with its own `children` in their places, in
`LedareBlockInfo.children` order) to that child's `LedareChildBaselinesInfo`
on `pdk`.""",
        "effective_inputs": """The File of this target's reason-free binary
`EffectiveInputs` on `pdk` (`info.effective_inputs[pdk]`). Never carries any
`why` reasons or check shortfalls.""",
        "has_layout": "Whether this target has a layout (`bool(info.layout)`).",
        "label": """The repository-qualified canonical Label of this block or
variant, as its LedareBlockInfo's `label`, used for deduplication across
repositories and hand-written aliases.""",
        "pdk": "The process name.",
        "reports": """This target's `LedareSignoffReportsInfo` on `pdk` when
`has_layout` is True (`name_<pdk>_signoff_reports`), or None when `has_layout`
is False.""",
    },
)

LedareMatchingEvidenceInfo = provider(
    doc = """What the matching reports of a block's or variant's parents read
of it on a process, gathered by its `name_<pdk>_matching_evidence`: its tested
index and those of every target below it, by which a parent's report knows
which cells blocks' own tests check (decisions/signoff.md, "A matching report
knows which cells blocks' own tests check from a tested index of each target,
..."), and its matching evidence, what its own report measured
(decisions/signoff.md, "A matching report's action writes the target's
matching evidence beside its report, ...").

Returned by a `testonly`, `manual` target with the block's visibility, as
`name_cells` and `name_<pdk>_child_baselines` have, which depends on nothing
of the target's sign-off, simulations, extraction, DRC, LVS or exceptions, so
that a parent's matching report reads none of them. A layoutless target has
one too, its index without a cell, so that a parent reaches the drawn targets
below it.""",
    fields = {
        "children": """Dict from each field of this target's effective children
(for a variant, its block's with its own `children` in their places, in
`LedareBlockInfo.children` order) to that child's
`LedareMatchingEvidenceInfo` on `pdk`.""",
        "evidence": """The File of the target's matching evidence on `pdk`, a
binary `MatchingEvidence` (ledare/signoff/matching/matching_evidence.proto),
which its `name_<pdk>_matching_report` writes beside its report: the
measurements of its cell alone, without the report's judgments, which a
parent's report compares its placements with. None of a target without a
layout.""",
        "index": """The File of the target's own tested index on `pdk`, a
binary `MatchingIndex` (ledare/signoff/matching/matching_index.proto) that its
`name_<pdk>_matching_index` writes: its label, the top of the cells that its
layout action drew (none without a layout) and its effective direct
children's labels.""",
        "indices": """A depset of the Files of the tested indices of the
target and of every target below it, at any depth, each once: what a parent's
report resolves the labels of its children's indices through.""",
        "label": """The repository-qualified canonical Label of this block or
variant, as its LedareBlockInfo's `label`.""",
        "pdk": "The process.",
    },
)

def check_process(info, pdk):
    """Fails unless `pdk` is one of the processes of the block of `info`.

    A rule that builds a check of a block on a process, from the block's
    LedareBlockInfo `info`, calls it first, so that a check on a process
    that the block has no parameters on fails to build, naming the
    processes that it has.

    Args:
      info: The block's LedareBlockInfo.
      pdk: The process.
    """
    if pdk not in info.processes:
        fail("%s has no parameters on %s, only on %s" % (info.block, pdk, ", ".join(info.processes)))

def exposed_by(info, label):
    """The block that limits a variant at `label` to the fields it exposes.

    A variant in the package of the block whose parameters message it is,
    its owner, may set any field; one in another package, or in another
    repository, only those that the owner exposes. Compared by the owner's
    Label, which carries its repository, not by its `block` string, which
    doesn't, and which `Label()` would resolve in Ledare's repository.

    Args:
      info: The LedareBlockInfo of the block that the variant names.
      label: The label of the variant's target.

    Returns:
      The owner's label as `block` is written in the main repository,
      `//<package>:<name>`, and canonical in another, which the variant's
      `--exposed-by` names; None in the owner's package.
    """
    owner = info.owner
    if (owner.repo_name, owner.package) == (label.repo_name, label.package):
        return None
    return str(owner) if owner.repo_name else "//%s:%s" % (owner.package, owner.name)

def check_layout(info):
    """Fails unless the block of `info` has a layout.

    A rule that reads the block's layout from its LedareBlockInfo `info`,
    to draw or check it, calls it first. The macros make such rules only
    for a block with a layout: a block's BUILD file states whether it has
    one (`layout`), and a variant's whether it has its block's (`layout`),
    which the variant's parameters and requirements check against the
    block's LedareBlockInfo, and which, False, leaves its own without one.
    So this fails only for a rule made by hand, naming the block.

    Args:
      info: The block's LedareBlockInfo.
    """
    if not info.layout:
        fail("%s has no layout, a stick diagram or a procedural layout, to draw or check" % info.block)

# More levels of blocks than any hierarchy has, as Starlark has no loop
# without a bound.
_DEEPEST = 100

def hierarchy(children, stops = {}):
    """The blocks below a target, each by its place, from the top down.

    Args:
      children: The target's children, a dict from a field to a child's
        LedareBlockInfo or LedareBlockUnderTestFilesInfo.
      stops: Dict from the text of a block's Label to whether to leave out
        what is below it.

    Returns:
      A list of structs of `place`, the fields that lead to the block joined
      by `/`, `field`, the last of them, `above`, the place of the block that
      places it, "" of the target itself, and `block`, its provider; each
      block after the one above it.
    """
    found = []
    above = [struct(place = "", children = children)]
    for _ in range(_DEEPEST):
        below = []
        for parent in above:
            for field, block in parent.children.items():
                place = parent.place + "/" + field if parent.place else field
                found.append(struct(above = parent.place, block = block, field = field, place = place))
                if not stops.get(str(block.label)):
                    below.append(struct(place = place, children = _providers(block)))
        if not below:
            return found
        above = below
    fail("blocks place each other more than %d deep" % _DEEPEST)

def _providers(block):
    """`block`'s children, each its own provider, as `hierarchy` takes them."""
    return {
        field: child.info if hasattr(child, "info") else child
        for field, child in block.children.items()
    }

def checked_pex_overrides(target, children, stated):
    """A target's `pex_overrides`, or a failure that names what is wrong.

    A block below it has a spec, and is on each of its processes, as its
    parent's checks of its children hold.

    Args:
      target: The target's label as its messages name it.
      children: Its effective children (`LedareBlockInfo.children`).
      stated: Dict from a target that it names to the level it states.

    Returns:
      Dict from the text of each named block's Label to its level
      (`LedareBlockInfo.pex_overrides`).
    """
    levels = {}
    named = {}
    for block, level in stated.items():
        info = block[LedareBlockInfo]
        label = str(info.label)
        if label in levels and levels[label] != level:
            fail("pex_overrides: %s states both %r and %r for %s" % (target, levels[label], level, info.block))
        levels[label] = level
        named[label] = info
    top = {field: child.info for field, child in children.items()}
    below = {str(place.block.label): place.block for place in hierarchy(top)}
    reached = {
        str(place.block.label): True
        for place in hierarchy(top, {label: level != "none" for label, level in levels.items()})
    }
    for label, level in levels.items():
        info = named[label]
        if label not in below:
            fail("pex_overrides: %s names %s, which it doesn't place: the blocks below it are %s" % (
                target,
                info.block,
                ", ".join(sorted([block.block for block in below.values()])) or "none",
            ))
        if label not in reached:
            fail("pex_overrides: %s names %s, which is only inside blocks whose extraction it states, whose netlists have its wiring already: leave it out, or state \"none\" for what places it" % (target, info.block))
        if level == "none":
            continue
        if not info.layout:
            fail("pex_overrides: %s states %r for %s, which has no layout to extract: name the blocks below it that have one" % (target, level, info.block))
    return levels

def splices(info):
    """Whether `info`'s simulations have the extraction of a block below it."""
    return any([level != "none" for level in info.pex_overrides.values()])

def effective_child_block_under_test_files(label, info, base, children):
    """Resolves and validates `info`'s effective children's `LedareBlockUnderTestFilesInfo`.

    Merges `base`'s children (for a variant) with `children` (the target's own
    declared children), then checks that the resulting fields and repository-
    qualified labels match `info.children` exactly.

    Args:
      label: Label of the rule target calling this helper, for errors.
      info: The block's or variant's LedareBlockInfo.
      base: Optional target carrying `LedareBlockUnderTestFilesInfo` (the base
        block's `<base>_block_under_test_files` for a variant, or None).
      children: Dict from child field to target carrying
        `LedareBlockUnderTestFilesInfo` (the target's own declared children).

    Returns:
      Dict from each field in `info.children` (in `info.children` order) to
      its `LedareBlockUnderTestFilesInfo`.
    """
    found = dict(base[LedareBlockUnderTestFilesInfo].children) if base else {}
    for field, target in children.items():
        found[field] = target[LedareBlockUnderTestFilesInfo]
    for field in found:
        if field not in info.children:
            fail("%s: unexpected block_under_test_files for unknown child field `%s` of %s" % (
                label,
                field,
                info.block,
            ))
    for field, child in info.children.items():
        if field not in found:
            fail("%s: missing block_under_test_files for child `%s` (%s)" % (
                label,
                field,
                child.info.block,
            ))
        if found[field].label != child.info.label:
            fail("%s: child `%s`'s block_under_test_files is %s's, not %s's" % (
                label,
                field,
                found[field].label,
                child.info.label,
            ))
    return {field: found[field] for field in info.children}

def effective_child_baselines(label, info, base, children, pdk):
    """Resolves and validates `info`'s effective children's `LedareChildBaselinesInfo` on `pdk`.

    Merges `base`'s children (for a variant) with `children` (the target's own
    declared children), then checks that the resulting fields, canonical
    repository-qualified labels, and process names match `info.children` on
    `pdk` exactly.

    Args:
      label: Label of the rule target calling this helper, for errors.
      info: The block's or variant's LedareBlockInfo.
      base: Optional target carrying `LedareChildBaselinesInfo` (the base
        block's `<base>_<pdk>_child_baselines` for a variant, or None).
      children: Dict from child field to target carrying
        `LedareChildBaselinesInfo` (the target's own declared children).
      pdk: Process name that every merged baseline must match.

    Returns:
      Dict from each field in `info.children` (in `info.children` order) to
      its `LedareChildBaselinesInfo`.
    """
    check_process(info, pdk)
    found = {}
    if base:
        base_baselines = base[LedareChildBaselinesInfo]
        if base_baselines.pdk != pdk:
            fail("%s: base child_baselines is on %s, not %s" % (
                label,
                base_baselines.pdk,
                pdk,
            ))
        found = dict(base_baselines.children)
    for field, target in children.items():
        child_baselines = target[LedareChildBaselinesInfo]
        if child_baselines.pdk != pdk:
            fail("%s: child `%s`'s child_baselines is on %s, not %s" % (
                label,
                field,
                child_baselines.pdk,
                pdk,
            ))
        found[field] = child_baselines
    for field in found:
        if field not in info.children:
            fail("%s: unexpected child_baselines for unknown child field `%s` of %s" % (
                label,
                field,
                info.block,
            ))
    for field, child in info.children.items():
        if field not in found:
            fail("%s: missing child_baselines for child `%s` (%s)" % (
                label,
                field,
                child.info.block,
            ))
        if found[field].label != child.info.label:
            fail("%s: child `%s`'s child_baselines is %s's, not %s's" % (
                label,
                field,
                found[field].label,
                child.info.label,
            ))
        if found[field].pdk != pdk:
            fail("%s: child `%s`'s child_baselines is on %s, not %s" % (
                label,
                field,
                found[field].pdk,
                pdk,
            ))
    return {field: found[field] for field in info.children}

def effective_matching_evidence(label, info, base, children, pdk):
    """Resolves and validates `info`'s effective children's `LedareMatchingEvidenceInfo` on `pdk`.

    Merges `base`'s children (for a variant) with `children` (the target's own
    declared children), then checks that the resulting fields, canonical
    repository-qualified labels, and process names match `info.children` on
    `pdk` exactly, as `effective_child_baselines` does of the sign-off's.

    Args:
      label: Label of the rule target calling this helper, for errors.
      info: The block's or variant's LedareBlockInfo.
      base: Optional target carrying `LedareMatchingEvidenceInfo` (the base
        block's `<base>_<pdk>_matching_evidence` for a variant, or None).
      children: Dict from child field to target carrying
        `LedareMatchingEvidenceInfo` (the target's own declared children).
      pdk: Process name that every merged provider must match.

    Returns:
      Dict from each field in `info.children` (in `info.children` order) to
      its `LedareMatchingEvidenceInfo`.
    """
    check_process(info, pdk)
    found = {}
    if base:
        base_evidence = base[LedareMatchingEvidenceInfo]
        if base_evidence.pdk != pdk:
            fail("%s: base matching_evidence is on %s, not %s" % (
                label,
                base_evidence.pdk,
                pdk,
            ))
        found = dict(base_evidence.children)
    for field, target in children.items():
        found[field] = target[LedareMatchingEvidenceInfo]
    for field in found:
        if field not in info.children:
            fail("%s: unexpected matching_evidence for unknown child field `%s` of %s" % (
                label,
                field,
                info.block,
            ))
    for field, child in info.children.items():
        if field not in found:
            fail("%s: missing matching_evidence for child `%s` (%s)" % (
                label,
                field,
                child.info.block,
            ))
        if found[field].label != child.info.label:
            fail("%s: child `%s`'s matching_evidence is %s's, not %s's" % (
                label,
                field,
                found[field].label,
                child.info.label,
            ))
        if found[field].pdk != pdk:
            fail("%s: child `%s`'s matching_evidence is on %s, not %s" % (
                label,
                field,
                found[field].pdk,
                pdk,
            ))
    return {field: found[field] for field in info.children}
