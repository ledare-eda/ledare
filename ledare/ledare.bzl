# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Bazel macros for Ledare blocks."""

load("@protobuf//bazel/common:proto_common.bzl", "proto_common")
load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_cc_link_params_info.bzl", "PyCcLinkParamsInfo")
load("@rules_python//python:py_info.bzl", "PyInfo")
load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare:runfiles.bzl", _rlocationpath = "rlocationpath")
load("//ledare/layout:layout.bzl", "LedareCellsInfo", "LedareDrcInfo", "LedareExtractionInfo", "LedareLayoutInfo", "LedareLvsInfo", "block_layout", "extracted_netlist", "layout_drc", "layout_extraction", "layout_gds", "layout_lvs", "layout_process", "layout_signoff", "layout_view")
load("//ledare/lint:pdk_names.bzl", "BLOCK_CODE")
load("//ledare/pdk:answers.bzl", "ANSWERS", "ANSWERS_ATTRS", "answers_action", "answers_inputs")
load("//ledare/pdk:pdks.bzl", "PDKS", "REPOSITORIES")
load("//ledare/schematic/procedural:script.bzl", "FINISH", "GENERATOR_FILE_ATTRS", "SCHEMATIC_KINDS", "generated_module", "generator_file_action", "legacy_generator", "schematic_kind", "schematic_problems", "schematic_stem", "script_circuit_actions", "shared_module_problems")
load("//ledare/signoff/table:table.bzl", "signoff_table_binary", "signoff_table_consistency_test")
load("//ledare/spec:report.bzl", "spec_report")
load("//ledare/spec:simulation.bzl", "RunnerPoolInfo", "SIGNOFF_PDK_ATTRS", "SYMMETRY_ATTRS", "SimulationsInfo", "channel_simulations", "electromigration_simulations", "file_arguments", "pool_reading_files", "signoff_block_files", "signoff_pdk_files", "spec_simulations", "symmetry_inputs", "symmetry_simulations", _simulation_schedule = "simulation_schedule")
load("//ledare/spec/runner:runner.bzl", "LedareSpecDataInfo", "hooks_spec", "spec_data", _spec_of_data = "spec_of_data")
load("//ledare/tables:tables.bzl", "ledare_table")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")
load(":block_attributes.bzl", "children_problem", "layout_golden_problem", "processes_of")
load(":block_info.bzl", "LedareBlockInfo", "check_layout", "check_process")
load(":dependency_test.bzl", "no_dependency_test", "no_judging_test")
load(":layout_file.bzl", "layout_problem")
load(":listing.bzl", "CHECKS", "ESTIMATES", "ESTIMATE_READERS", "GUIDELINE_CHECKS", "GUIDELINE_MATCHING_RULES", "LINE_BREAKS", "check_estimates", "check_unsimulated", "estimate_arguments", "estimate_figure_arguments", "estimate_reason_arguments", "estimates_of", "planned_estimate_arguments", "sweep_estimate_arguments", "unsimulated_arguments", "unsimulated_words")
load(":single_cpu.bzl", "SINGLE_CPU_ENV", "single_cpu_action")

visibility("public")

simulation_schedule = _simulation_schedule

# A block's spec as data, its bench and spec files, for `ledare_block`'s
# `spec` (ledare/spec/runner/runner.bzl).
spec_of_data = _spec_of_data

# The module of a spec of data's class, whose reference names its file
# (ledare/spec/data_spec.py, `MODULE`).
_DATA_SPEC_MODULE = "ledare.spec.data_spec"

# The symmetry test's simulation stages: as many as its calibration's
# measurement takes (`MAX_STAGES` in ledare/signoff/measure/symmetry_plan.rs).
_SYMMETRY_STAGES = 3

# What a block's code may import of Ledare's, which every block's code
# gets. No simulator: a block's code simulates nothing, as its benches and
# specs are data and its measurement types' libraries are their own
# (`ledare_measurement`), so that what draws its layout carries none of it.
_FRAMEWORK_DEPS = [
    Label("//ledare/spec/measurements:analysis"),
    Label("//ledare:units"),
    Label("//ledare/pdk"),
    Label("//ledare/circuit:circuit_py_pb2"),
    Label("//ledare:parameters_py_pb2"),
    Label("//ledare:units_py_pb2"),
    Label("//ledare/schematic"),
    Label("//ledare/schematic:parts"),
    Label("//third_party/python:protobuf"),
    Label("@pypi//numpy"),
]

def _unusable_impl(ctx):
    fail(ctx.attr.reason)

# A target that fails to build when it is analysed, i.e. when anything that
# is built depends on it, saying why. Tag it "manual", so that `//...` skips it.
_unusable = rule(
    implementation = _unusable_impl,
    attrs = {"reason": attr.string(mandatory = True)},
)

_FactsInfo = provider(
    doc = """What a block or a variant is, as its BUILD file states it when it
loads, for the extraction of its exceptions file and a shared file's
`ledare_exceptions`: its `name_facts`, which depends on nothing, so that a
shared file's target can read every reader's facts while each reader's
extraction depends on the shared target (decisions/signoff.md, "A
check's accepted shortfalls and opt-outs live in the target's exceptions
file; ...").""",
    fields = {
        "exceptions": "The label of the exceptions that it names, a `.txtpb` file or a `ledare_exceptions` target, as a canonical string, or \"\" where it names none.",
        "has_layout": "Whether it has a layout.",
        "has_spec": "Whether it has a spec.",
        "label": "The target's label, beside its facts' (`<target>_facts`), which a `ledare_exceptions` compares with the label that it lists, so that an alias in the facts' place names no other target.",
        "processes": "The target's processes, a list of PDK names.",
        "target": "The target's name in its package, as a file's `target:` lines name it.",
        "unfinished": "The processes on which it is declared unfinished.",
    },
)

def _facts_impl(ctx):
    return [_FactsInfo(
        label = ctx.label.same_package_label(ctx.attr.target),
        target = ctx.attr.target,
        processes = ctx.attr.processes,
        has_layout = ctx.attr.has_layout,
        has_spec = ctx.attr.has_spec,
        unfinished = ctx.attr.unfinished,
        exceptions = ctx.attr.exceptions,
    )]

# A block's or a variant's facts (`_FactsInfo`), `name_facts`, which every
# block and variant declares, whether it names exceptions or not, so that a
# `ledare_exceptions` that lists it can tell that it names none.
_facts = rule(
    implementation = _facts_impl,
    attrs = {
        "exceptions": attr.string(),
        "has_layout": attr.bool(mandatory = True),
        "has_spec": attr.bool(mandatory = True),
        "processes": attr.string_list(mandatory = True),
        "target": attr.string(mandatory = True),
        "unfinished": attr.string_list(),
    },
)

def _reader(facts):
    """A reader's spec for the extraction's `--reader`, from its facts."""
    return "%s|%s|%d|%d" % (
        facts.target,
        ",".join(facts.processes),
        1 if facts.has_layout else 0,
        1 if facts.has_spec else 0,
    )

_SharedExceptionsInfo = provider(
    doc = "An exceptions file that several targets read, from `ledare_exceptions`.",
    fields = {
        "file": "The exceptions file, a source `.txtpb` File.",
        "readers": "Dict from each reader's name to its spec for `--reader` (`_reader`).",
    },
)

def _shared_exceptions_impl(ctx):
    # A shared target is a target, not a file: a `.txtpb` label is a file that
    # one target reads, which the macros tell apart by the extension.
    if ctx.label.name.endswith(".txtpb"):
        fail("%s: a ledare_exceptions target's name mustn't end with .txtpb, which names a file that one target reads: name it after its file, as `<stem>_shared_exceptions`" % ctx.label)

    # Its file is a source file of the package, named as itself, not through
    # a filegroup or an alias. The label as the macro was given it, as
    # `ctx.attr.src.label` is an alias's actual's.
    src = ctx.file.src
    declared_src = Label(ctx.attr.declared_src)
    if (
        not src.is_source or
        src.owner != declared_src or
        src.owner.repo_name != ctx.label.repo_name or
        src.owner.package != ctx.label.package
    ):
        fail("%s: src (%s) must be a source .txtpb file of //%s, named as itself, not %s" % (
            ctx.label,
            declared_src,
            ctx.label.package,
            src.owner,
        ))
    if len(ctx.attr.targets) != len(ctx.attr.facts):
        fail("%s: has %d targets and %d facts" % (ctx.label, len(ctx.attr.targets), len(ctx.attr.facts)))
    readers = {}
    for declared, target in zip(ctx.attr.targets, ctx.attr.facts):
        facts = target[_FactsInfo]
        label = Label(declared)
        if label.repo_name != ctx.label.repo_name or label.package != ctx.label.package:
            fail("%s: targets lists %s, which isn't of //%s: a shared exceptions file's readers are of its package" % (
                ctx.label,
                label,
                ctx.label.package,
            ))

        # The facts that its derived label resolves to must be the listed
        # target's own, so that an alias in the facts' place can't list
        # another target under its name.
        if facts.label != label:
            fail("%s: targets lists :%s, whose facts, :%s_facts, are those of %s: a target's facts are its own `<target>_facts`" % (
                ctx.label,
                label.name,
                label.name,
                facts.label,
            ))
        if facts.target in readers:
            fail("%s: targets lists :%s twice" % (ctx.label, facts.target))
        if facts.exceptions != str(ctx.label):
            fail("%s: targets lists :%s, which names %s: give it `exceptions = \":%s\"`, or take it out of targets" % (
                ctx.label,
                facts.target,
                "%s as its exceptions" % facts.exceptions if facts.exceptions else "no exceptions",
                ctx.label.name,
            ))
        readers[facts.target] = _reader(facts)
    return [
        DefaultInfo(files = depset([src])),
        _SharedExceptionsInfo(file = src, readers = readers),
    ]

_shared_exceptions = rule(
    implementation = _shared_exceptions_impl,
    attrs = {
        # The canonical label of `src` as `ledare_exceptions` was given it,
        # which the file's own label must be.
        "declared_src": attr.string(mandatory = True),
        # The facts of the targets that read the file, `<target>_facts`, in
        # the order of `targets`.
        "facts": attr.label_list(mandatory = True, allow_empty = False, providers = [_FactsInfo]),
        "src": attr.label(allow_single_file = [".txtpb"], mandatory = True),
        # The canonical labels of the targets that read the file, as
        # `ledare_exceptions` lists them, which their facts must name.
        "targets": attr.string_list(mandatory = True),
    },
)

def _ledare_exceptions_impl(name, visibility, src, targets, **kwargs):
    _shared_exceptions(
        name = name,
        src = src,
        declared_src = str(src),
        facts = [target.same_package_label(target.name + "_facts") for target in targets],
        targets = [str(target) for target in targets],
        visibility = visibility,
        **kwargs
    )

ledare_exceptions = macro(
    doc = """An exceptions file that several blocks and variants read, which
names them. A file that one target reads is named by the target as a file,
`exceptions = "inverter_exceptions.txtpb"`; one that several read is this
target, which each of them names, `exceptions = ":strongarm_shared_exceptions"`:

```python
ledare_exceptions(
    name = "strongarm_shared_exceptions",
    src = "strongarm_exceptions.txtpb",
    targets = [
        ":strongarm",
        ":strongarm_four_tracks",
    ],
)
```

The readers are held both ways: it fails to build for a target of `targets`
that names other exceptions or none, and each reader's extraction,
`<target>_exceptions_extract`, fails for this target where `targets` lacks the
reader. Each reader still extracts the file for itself, its own entries on its
own processes, validated against every reader of `targets`, whose names the
file's `target:` lines are held equal to (decisions/signoff.md, "A
check's accepted shortfalls and opt-outs live in the target's exceptions file;
...").""",
    implementation = _ledare_exceptions_impl,
    inherit_attrs = "common",
    attrs = {
        "src": attr.label(
            doc = "The exceptions file, a `.txtpb` source file of the package (`ledare.Exceptions`, ledare/exceptions.proto).",
            mandatory = True,
            allow_single_file = [".txtpb"],
            configurable = False,
        ),
        "targets": attr.label_list(
            doc = "The blocks and variants of the package that read the file, each of which names this target as its `exceptions`.",
            mandatory = True,
            configurable = False,
        ),
    },
)

_ExceptionsInfo = provider(
    doc = "Extracted binary exception files for one target.",
    fields = {
        "checks": "Dict from pdk to dict from check key to CheckExceptions binary File.",
        "electromigration_opt_out": "CheckExceptions binary File holding only whether electromigration opts out.",
        "guidelines": "Dict from pdk to GuidelineDeclines binary File.",
        "transient_figures": "Dict from pdk to TransientFigures binary File.",
        "validation": "Depset of File(s) produced by extraction, wired into `_validation`.",
    },
)

def _exceptions_extract_impl(ctx):
    facts = ctx.attr.facts[_FactsInfo]
    if _SharedExceptionsInfo in ctx.attr.exceptions:
        # A file that several targets read: its readers are those that its
        # `ledare_exceptions` lists, each of which names it (which the
        # shared target checks), and this target must be one.
        shared = ctx.attr.exceptions[_SharedExceptionsInfo]
        if facts.target not in shared.readers:
            fail("%s: names %s as its exceptions, whose targets don't list it: add \":%s\" to its targets" % (
                facts.target,
                ctx.attr.exceptions.label,
                facts.target,
            ))
        source_file = shared.file
        readers = [shared.readers[reader] for reader in sorted(shared.readers)]
    else:
        # A file that this target alone reads, named as a source file of
        # the package, not an alias or a rule's output in its place.
        source_file = ctx.file.exceptions
        named = Label(facts.exceptions)
        if (
            not source_file.is_source or
            source_file.owner.repo_name != ctx.label.repo_name or
            source_file.owner.package != ctx.label.package or
            source_file.owner.name != named.name
        ):
            fail(
                "%s: exceptions (%s) must be a direct source .txtpb file in //%s, not %s" % (
                    facts.target,
                    named.name,
                    ctx.label.package,
                    source_file.owner,
                ),
            )
        readers = [_reader(facts)]
    checks_out = {}
    guidelines_out = {}
    transient_figures_out = {}
    outputs = []
    raw_args = [
        "--file=" + source_file.path,
        "--target=" + facts.target,
    ]
    for reader in readers:
        raw_args.append("--reader=" + reader)
    for pdk in PDKS:
        raw_args.append("--known-pdk=" + pdk)
    for pdk in facts.unfinished:
        raw_args.append("--unfinished=" + pdk)
    for check_name, spec in sorted(CHECKS.items()):
        raw_args.append("--check=%s|%d|%d|%d|%d|%d|%s" % (
            check_name,
            1 if spec.figure else 0,
            1 if spec.layout else 0,
            1 if spec.opt_out else 0,
            1 if spec.spec else 0,
            1 if spec.unfinished else 0,
            spec.opt_out_follows,
        ))
    for pdk, check_names in sorted(GUIDELINE_CHECKS.items()):
        for check_name in sorted(check_names):
            raw_args.append("--guideline-check=%s|%s" % (pdk, check_name))
    for pdk, rule_names in sorted(GUIDELINE_MATCHING_RULES.items()):
        for rule_name in sorted(rule_names):
            raw_args.append("--guideline-matching-rule=%s|%s" % (pdk, rule_name))
    for pdk in facts.processes:
        by_check = {}
        for check_name in sorted(CHECKS):
            out = ctx.actions.declare_file("%s/%s/%s.binpb" % (ctx.label.name, pdk, check_name))
            by_check[check_name] = out
            outputs.append(out)
            raw_args.append("--out-check=%s|%s|%s" % (pdk, check_name, out.path))
        checks_out[pdk] = by_check
        guide_out = ctx.actions.declare_file("%s/%s/guidelines.binpb" % (ctx.label.name, pdk))
        guidelines_out[pdk] = guide_out
        outputs.append(guide_out)
        raw_args.append("--out-guidelines=%s|%s" % (pdk, guide_out.path))
        tf_out = ctx.actions.declare_file("%s/%s/transient_figures.binpb" % (ctx.label.name, pdk))
        transient_figures_out[pdk] = tf_out
        outputs.append(tf_out)
        raw_args.append("--out-transient-figures=%s|%s" % (pdk, tf_out.path))
    opt_out = ctx.actions.declare_file("%s/electromigration_opt_out.binpb" % ctx.label.name)
    outputs.append(opt_out)
    raw_args.append("--out-opt-out=electromigration|" + opt_out.path)
    action_args = ctx.actions.args()
    action_args.use_param_file("@%s", use_always = True)
    action_args.set_param_file_format("multiline")
    action_args.add_all(raw_args)
    single_cpu_action(
        ctx,
        runner = ctx.attr._extract[DefaultInfo].files_to_run,
        args = [action_args],
        inputs = [source_file],
        outputs = outputs,
        mnemonic = "LedareExceptions",
        progress_message = "Extracting exceptions for %{label}",
    )
    validation = depset([opt_out])
    return [
        DefaultInfo(files = depset(outputs)),
        _ExceptionsInfo(
            checks = checks_out,
            electromigration_opt_out = opt_out,
            guidelines = guidelines_out,
            transient_figures = transient_figures_out,
            validation = validation,
        ),
        OutputGroupInfo(_validation = validation),
    ]

# A target's extraction of its exceptions file, `name_exceptions_extract`,
# which validates the file against every target that reads it and writes this
# target's entries, per process and check.
_exceptions_extract = rule(
    implementation = _exceptions_extract_impl,
    attrs = {
        # The exceptions that the target names: a `.txtpb` source file, which
        # it alone reads, or a `ledare_exceptions` target.
        "exceptions": attr.label(allow_single_file = [".txtpb"], mandatory = True),
        # The target's own facts, `name_facts`.
        "facts": attr.label(mandatory = True, providers = [_FactsInfo]),
        "_extract": attr.label(default = "//ledare/exceptions:exceptions_extract", executable = True, cfg = "exec"),
    },
)

def _single_file(target):
    """The one file of `target`, such as a built parameter file."""
    files = target.files.to_list()
    if len(files) != 1:
        fail("%s has %d files, not one" % (target.label, len(files)))
    return files[0]

_BlockCellsInfo = provider(
    doc = """A block's cells on each process on which it has a layout, as
its layout actions drew them, which its `name_cells` gathers from its
`name_<pdk>_gds` (LedareCellsInfo), for the layout actions of the blocks
that place it (`_children_cells`).""",
    fields = {
        "block": "The block's label, as its LedareBlockInfo's `block`.",
        "cells": """Dict from each of the block's processes to the File of
its cells there, a binary Library; empty for a block without a layout.""",
    },
)

def _output_group_validation(target):
    """The `_validation` depset of `target`, or None."""
    if OutputGroupInfo in target and hasattr(target[OutputGroupInfo], "_validation"):
        return target[OutputGroupInfo]._validation
    return None

def _block_cells_impl(ctx):
    found = [target[LedareCellsInfo] for target in ctx.attr.gds]
    validations = [
        v
        for v in [_output_group_validation(ctx.attr.block)] + [
            _output_group_validation(target)
            for target in ctx.attr.gds
        ]
        if v
    ]
    providers = [_BlockCellsInfo(
        block = ctx.attr.block[LedareBlockInfo].block,
        cells = {cells.pdk: cells.cells for cells in found},
    )]
    if validations:
        providers.append(OutputGroupInfo(_validation = depset(transitive = validations)))
    return providers

# A block's cells on each of its processes, `name_cells`, which its
# `name_<pdk>_gds` return, gathered for the blocks that place it, whose
# `name` depends on it (`_children_cells`): every block has one, with no
# cells without a layout, so that a parent never names a target that its
# child doesn't have.
_block_cells = rule(
    implementation = _block_cells_impl,
    attrs = {
        # The block's `name` (`name_library` for an unfinished block, or
        # for one without a spec), whose LedareBlockInfo names it.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # Its `name_<pdk>_gds` on each of its processes, for a block with a
        # layout.
        "gds": attr.label_list(providers = [LedareCellsInfo]),
    },
)

_SchematicCircuitInfo = provider(
    doc = """A block's circuit on a process from its schematic alone, which
`name_<pdk>_schematic_circuit` writes, for its `name_schematic_circuits`
(`_block_circuits`), `name_schematic_views` (`_block_schematic_views`),
`name_<pdk>_schematic_render` (`_schematic_render`) and
`name_<pdk>_schematic_view` (`_schematic_view`).""",
    fields = {
        "circuit": "The File of the circuit, a binary Package.",
        "declarations": "The File of the declarations (`name_<pdk>_declarations.binpb`) for a schematic file (`.schi` or `.schi.star`), or None.",
        "pdk": "The process.",
        "scene": "The File of the resolved Scene (`name_<pdk>_scene.binpb`) for a `.schi` block, or None.",
        "symbol": "The File of the block's Symbol (`name_<pdk>_symbol.binpb`) for a schematic file (`.schi` or `.schi.star`), or None.",
    },
)

_BlockCircuitsInfo = provider(
    doc = """A block's circuit from its schematic on each of its processes,
which its `name_schematic_circuits` gathers from its
`name_<pdk>_schematic_circuit`, for the front ends' actions of the blocks
whose schematic files place it (`_children_circuits`).""",
    fields = {
        "block": "The block's label, as its LedareBlockInfo's `block`.",
        "circuits": """Dict from each of the block's processes to the File
of its circuit there, a binary Package.""",
        "symbols": """Dict from each of the block's processes to the File
of its schematic Symbol there (for `.schi` and `.schi.star` blocks; empty
otherwise). Never carries `scene`, so editing a child's internal drawing does
not rebuild a parent.""",
    },
)

def _block_circuits_impl(ctx):
    found = [target[_SchematicCircuitInfo] for target in ctx.attr.circuits]
    return [_BlockCircuitsInfo(
        block = ctx.attr.block[LedareBlockInfo].block,
        circuits = {circuit.pdk: circuit.circuit for circuit in found},
        symbols = {circuit.pdk: circuit.symbol for circuit in found if circuit.symbol},
    )]

# A block's circuit from its schematic on each of its processes,
# `name_schematic_circuits`, which its `name_<pdk>_schematic_circuit`
# write, gathered for the blocks whose schematic files place it, whose
# `name` depends on it (`_children_circuits`), as `name_cells` gathers its
# cells: every block and variant has one, so that a parent never names a
# target that its child doesn't have (proposals/done/procedural_schematics.md,
# "The children's circuits").
_block_circuits = rule(
    implementation = _block_circuits_impl,
    attrs = {
        # The block's `name` (`name_library`), whose LedareBlockInfo names
        # it.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # Its `name_<pdk>_schematic_circuit` on each of its processes.
        "circuits": attr.label_list(mandatory = True, providers = [_SchematicCircuitInfo]),
    },
)

_BlockSchematicViewsInfo = provider(
    doc = """A block's schematic view inputs on each of its processes,
gathered by `name_schematic_views` (`_block_schematic_views`) from its
`name_<pdk>_schematic_circuit` (`_SchematicCircuitInfo`) and its own
children's `_BlockViewChildrenInfo`, for hierarchical inspection in the
schematic view of parents that place it (`_children_views`). Kept apart
from `_BlockCircuitsInfo` so editing a child's drawing never enters a
parent's circuit, declarations or front-end actions.""",
    fields = {
        "block": "The block's label, as its LedareBlockInfo's `block`.",
        "children": """Dict from each child field of this block to its
child's `_BlockSchematicViewsInfo`, transitively.""",
        "script": """The File of the block's schematic file (`.schi` or
`.schi.star`).""",
        "views": """Dict from each of the block's processes to a struct of
`scene` (File for `.schi`, else None) and `declarations` (File for `.schi`
or `.schi.star`).""",
    },
)

_BlockViewChildrenInfo = provider(
    doc = """The schematic view inputs of a block's children, returned by
`_block` alongside `LedareBlockInfo` (and forwarded by a variant's
`_block` from its block) so that only `_schematic_view` and
`_block_schematic_views` read them.""",
    fields = {
        "children": """Dict from each field of the block's parameters to
its child's `_BlockSchematicViewsInfo`; empty for a leaf block or a block
whose schematic is not a `.schi` file.""",
    },
)

def _block_schematic_views_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    view_children = ctx.attr.block[_BlockViewChildrenInfo].children if _BlockViewChildrenInfo in ctx.attr.block else {}
    found = [target[_SchematicCircuitInfo] for target in ctx.attr.circuits]
    return [_BlockSchematicViewsInfo(
        block = info.block,
        script = info.script.file,
        views = {
            circuit.pdk: struct(
                scene = circuit.scene,
                declarations = circuit.declarations,
            )
            for circuit in found
        },
        children = view_children,
    )]

# A block's schematic view inputs on each of its processes,
# `name_schematic_views`, gathered for the schematic views of parents that
# place it (`_children_views`), as `name_schematic_circuits` gathers its
# circuits: every block and variant has one, so a parent never names a
# target that its child doesn't have, while `_BlockCircuitsInfo` continues
# to carry no scenes.
_block_schematic_views = rule(
    implementation = _block_schematic_views_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "circuits": attr.label_list(mandatory = True, providers = [_SchematicCircuitInfo]),
    },
)

def _children_of(targets, cells = [], circuits = []):
    """The children that `targets` name, as LedareBlockInfo has them.

    Args:
      targets: Dict from a field of the parent's parameters to the child's
        target, a block's `name`, which returns its LedareBlockInfo.
      cells: The children's `name_cells` targets, which return their cells
        on each of their processes (_BlockCellsInfo), for a parent with a
        layout, which places them; none for one without.
      circuits: The children's `name_schematic_circuits` targets, which
        return their circuits from their schematics on each of their
        processes (_BlockCircuitsInfo), for a parent whose schematic is a
        file, which reads them; none for one of Python's.

    Returns:
      A dict from each field to a struct of the child's `info`, its own
      LedareBlockInfo, whole, from which each rule reads what it needs (its
      `children` are its own, as this gives them); and the three things
      that aren't the provider's: `cells`, a dict from each process to the
      File of the cells that its layout action drew there, which the
      parent's layout action places, empty without `cells`; `circuits`, a
      dict from each process to the File of its circuit from its schematic
      there, which the front end's action of the parent's schematic file
      reads, empty without `circuits`; and `symbols`, a dict from each
      process to the File of its schematic symbol there, where its
      schematic is a file, empty without `circuits` or for one of
      Python's.
    """
    drawn = {found.block: found.cells for found in [target[_BlockCellsInfo] for target in cells]}
    built = {found.block: found.circuits for found in [target[_BlockCircuitsInfo] for target in circuits]}
    built_symbols = {found.block: found.symbols for found in [target[_BlockCircuitsInfo] for target in circuits]}
    children = {}
    for field, target in targets.items():
        info = target[LedareBlockInfo]
        children[field] = struct(
            info = info,
            cells = drawn.get(info.block, {}),
            circuits = built.get(info.block, {}),
            symbols = built_symbols.get(info.block, {}),
        )
    return children

def _child_arguments(children, pdk, path, prefix = "", uses = False, cooler_exempt = False, generators = True):
    """The `--child` arguments of `children` on `pdk`, and their files.

    Each is `--child=<field>|<label>|<generator file>|<path>`, which
    ledare/child.py reads, after `prefix`; with `uses`, each followed by
    `--child-use=<field>|<spec>|<requirements path>`, the child's use,
    which the children test reads (`cooler`), the path empty when the
    parent is already exempt (`cooler_exempt`) or for a child that has no
    layout, which has no electromigration check and states no lifetime (an
    electromigration opt-out in its exceptions file is passed separately
    via `--listed-child`). It fails if a child has no parameters on `pdk`,
    naming the processes that it has.

    Args:
      children: Dict from a field to its child, as `_children_of` gives it.
      pdk: The process.
      path: The function that gives a File's path as the tool finds it.
      prefix: What each argument's value starts with: a sweep's, which
        has every process's children, `<pdk>=`.
      uses: Whether to give each child's use too, its spec and its
        requirements on `pdk`, only for the children test, so that a
        child's requirements reach no other tool's inputs.
      cooler_exempt: Whether the parent is already exempt from `cooler`,
        so child requirements need not be passed or added to runfiles.
      generators: Whether the tool reads the children's generator files,
        which `files` then holds; the pool's readings, a Rust program that
        builds no block, compare them by their paths alone, so that an edit
        of a child's schematic that changes no circuit reruns none of them.

    Returns:
      A struct of `args`, a list of arguments, and `files`, the children's
      generator files, with `generators`, and parameter files on `pdk`, and
      with `uses` their requirement files and the files of their specs of
      data.
    """
    args = []
    files = []
    for field, found in children.items():
        child = found.info
        check_process(child, pdk)
        file = child.parameters_files[pdk]
        args.append("--child=%s%s|%s|%s|%s" % (prefix, field, child.block, path(child.generator), path(file)))
        files += ([child.generator] if generators else []) + [file]
        if uses:
            # A child has a spec, as a block without one can't be used.
            exempt = cooler_exempt or not child.layout
            requirements = "" if exempt else path(child.requirements_files[pdk])
            if requirements:
                files.append(child.requirements_files[pdk])

            # A child's spec of data is a file of its own, which the
            # test imports from its runfiles.
            if child.spec_file:
                files.append(child.spec_file)
            args.append("--child-use=%s%s|%s|%s" % (prefix, field, child.spec, requirements))
    return struct(args = args, files = files)

def _path(file):
    """`file`'s path in the execution root, as an action's argument."""
    return file.path

def _variant_block(ctx, pdk):
    """The LedareBlockInfo of a variant's block, `ctx.attr.block`, checked.

    A variant's targets are a complete block's, with a spec, on the block's
    processes, so its block must have one and `pdk` must be one of its
    processes. A block without a spec, which nothing can judge, is refused
    also where a variant reaches it as `name_library` rather than `name`,
    which fails to build. And they are a block's with a layout, or
    without one, as the variant states (`has_layout`, the rules'
    `layoutless`), which must be whether its block has one. Each rule that
    builds a variant's files from its block calls this first, and every
    target of the variant reads those files.

    Args:
      ctx: The rule's context, whose `block` is the variant's block, and
        `layoutless` whether the variant states that it has no layout.
      pdk: The process.

    Returns:
      The block's LedareBlockInfo.
    """
    info = ctx.attr.block[LedareBlockInfo]
    if not info.spec:
        fail("%s has no spec, which nothing could judge a variant of it by, so it has no variants" % info.block)
    if pdk not in info.processes:
        fail("%s: a variant's processes are its block's, and %s has no parameters on %s, only on %s" % (ctx.label, info.block, pdk, ", ".join(info.processes)))

    # Whether its block has a layout decides which targets a variant has,
    # which its macro chose when BUILD files loaded and can't read of a
    # block in another package, so a variant states it; it must agree with
    # the block, so that no variant lacks the checks of its block's layout,
    # nor has checks of a layout that its block lacks.
    if ctx.attr.layoutless == bool(info.layout):
        if ctx.attr.layoutless:
            fail("%s: the variant states `has_layout = False`, but its block %s has a layout, which the variant's checks would leave out: remove `has_layout = False` from its ledare_variant" % (ctx.attr.source, info.block))
        fail("%s: the variant's block %s has no layout, so the variant has none to draw or check: state `has_layout = False` in its ledare_variant" % (ctx.attr.source, info.block))
    return info

_MERGE_PARAMETERS = attr.label(
    default = Label("//ledare/params:merge_parameters"),
    executable = True,
    cfg = "exec",
)

_BlockProtoBinaryInfo = provider(
    doc = "A block or variant raw parameter/requirement file compiled to binary by `binary_proto` (or passed through if already `.binpb`).",
    fields = {
        "file": "The compiled `.binpb` File.",
        "source_short_path": "The original input's `short_path`, for provenance labels and diagnostics without making the `.txtpb` a downstream action input.",
    },
)

_BuiltProtoInfo = provider(
    doc = "Stage-1 raw input metadata carried by `_block_parameters` and `_block_requirements` for `_parameters_view`.",
    fields = {
        "raw_file": "The compiled raw `.binpb` File, or None.",
        "raw_short_path": "The original raw input's `short_path`, or None.",
    },
)

def _merge_child_arguments(children, pdk):
    """The `--child` arguments, input files and descriptor sets for `merge_parameters`.

    Each child is passed as `<field>|<target>|<child_parameters_type>|<child.binpb>`.
    """
    args = []
    files = []
    descriptors = []
    for field, found in children.items():
        child = found.info
        check_process(child, pdk)
        file = child.parameters_files[pdk]
        args.append("--child=%s|%s|%s|%s" % (field, child.block, child.script.parameters_type, file.path))
        files.append(file)
        descriptors.append(child.script.descriptors)
    return struct(args = args, files = files, descriptors = descriptors)

def _stage1_input(ctx, message, descriptor_sets):
    """Resolves the optional Stage-1 raw binary input for `_block_parameters` / `_block_requirements`."""
    if ctx.attr.file_binary and ctx.file.file:
        fail("%s takes `file_binary` or `file`, not both" % ctx.label)
    if ctx.attr.file_binary:
        fb = ctx.attr.file_binary[_BlockProtoBinaryInfo]
        return fb.file, fb.source_short_path
    if ctx.file.file:
        src = ctx.file.file
        if src.extension == "binpb":
            return src, src.short_path
        compiled = ctx.actions.declare_file(ctx.label.name + "_raw.binpb")
        binary_proto_action(
            ctx,
            src = src,
            out = compiled,
            message = message,
            descriptor_sets = depset(descriptor_sets),
            allow_partial = True,
            allow_extensions = True,
        )
        return compiled, src.short_path
    return None, None

def _block_parameters_impl(ctx):
    pdk = ctx.attr.pdk
    out = ctx.outputs.out or ctx.actions.declare_file(ctx.label.name + ".binpb")
    inputs = []
    if ctx.attr.block:
        # A variant's: over its block's built binary parameters on the process,
        # with the block's message, descriptors and children from its
        # LedareBlockInfo.
        if ctx.attr.children or ctx.attr.message or ctx.file.descriptors:
            fail("%s: a variant's parameters take the message, descriptors and children from its block's LedareBlockInfo" % ctx.label)
        info = _variant_block(ctx, pdk)
        children = info.children
        message = info.script.parameters_type
        own_descriptors = info.script.descriptors
        base = info.parameters_files[pdk]
        inputs.append(base)
        variant = [
            "--variant-of=" + info.block,
            "--base-binpb=" + base.path,
            "--base-path=" + base.short_path,
        ]

        # Outside the package of the block whose parameters message it is,
        # its owner, a variant sets only what that block exposes: a variant
        # of a variant, or of an alias, is compared with the owner, not with
        # the target that it names.
        owner = Label(info.owner)
        if (owner.repo_name, owner.package) != (ctx.label.repo_name, ctx.label.package):
            variant.append("--exposed-by=" + info.owner)
    else:
        if not ctx.attr.message or not ctx.file.descriptors:
            fail("%s needs `message` and `descriptors` (or `block` for a variant)" % ctx.label)

        # A child without a spec can't be judged, so nothing may use it,
        # also where its package names its `name_library`, which its `name`
        # refuses in its place.
        for field, target in ctx.attr.children.items():
            child = target[LedareBlockInfo]
            if not child.spec:
                fail("%s: its child in `%s`, %s, has no spec, so nothing can judge it, and no other block can use it until it has one" % (ctx.attr.source, field, child.block))

        # A parent with a layout places each child's cell, as the child's
        # own tests check it, so each child must have a layout.
        if not ctx.attr.layoutless:
            for field, target in ctx.attr.children.items():
                child = target[LedareBlockInfo]
                if not child.layout:
                    fail("%s: the parent has a layout, but its child in `%s`, %s, has none, so the parent's layout would place a cell that no test of the child's draws: give %s a layout, or leave out the parent's" % (ctx.attr.source, field, child.block, child.block))
        children = _children_of(ctx.attr.children)
        message = ctx.attr.message
        own_descriptors = ctx.file.descriptors
        variant = []

    passed = _merge_child_arguments(children, pdk)
    descriptor_sets = []
    seen_desc = {}
    for desc in [own_descriptors] + passed.descriptors:
        if desc.path not in seen_desc:
            seen_desc[desc.path] = True
            descriptor_sets.append(desc)

    raw_file, raw_short = _stage1_input(ctx, message, descriptor_sets)
    arguments = ["--kind=parameters"] + [
        "--descriptor-set=" + d.path
        for d in descriptor_sets
    ] + [
        "--message=" + message,
        "--source=" + ctx.attr.source,
        "--values=" + ctx.attr.values,
        "--out-binpb=" + out.path,
    ] + variant
    inputs += descriptor_sets + passed.files
    if raw_file:
        arguments += [
            "--file-binpb=" + raw_file.path,
            "--file-path=" + raw_short,
        ]
        inputs.append(raw_file)
    ctx.actions.run(
        executable = ctx.executable._merge_parameters,
        arguments = arguments + passed.args,
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareParameters",
        progress_message = "Filling in the children of %{label}" if ctx.attr.children else "Building the parameters of %{label}",
    )
    return [
        DefaultInfo(files = depset([out]), data_runfiles = ctx.runfiles(files = [out])),
        _BuiltProtoInfo(raw_file = raw_file, raw_short_path = raw_short),
    ]

# A block's, parent's, or variant's parameters on a process, `<name>.binpb`
# (in `rules_for_tests` as `block_parameters`): deterministic binary proto
# built by `//ledare/params:merge_parameters` from its optional Stage-1
# compiled raw parameter file (`file_binary` or `file`), inline `values`,
# optional base block (`block`, for a `ledare_variant`), and optional
# `children` filled in from each child's built `.binpb` parameters.
# Depending on the children's `name`s, it fails to build, with the reason,
# for an unfinished child or one without a spec, also as its `name_library`,
# for a child without parameters on the process, and for a child without a
# layout, where the parent has one; a variant's, for a block without a spec,
# without parameters on the process, or whose layout the variant misstates
# (`_variant_block`). `merge_parameters` fails if the parent's file or values
# set a child's field, or a variant's a field that it may not set. In the
# runfiles of what has it in its `data`, as a genrule's outputs are.
_block_parameters = rule(
    implementation = _block_parameters_impl,
    attrs = {
        # A variant's block, whose LedareBlockInfo gives the parameters that
        # the variant's merge over, the message, descriptors and children; or
        # else `message`, `descriptors`, and optional `children`.
        "block": attr.label(providers = [LedareBlockInfo]),
        # Dict from a field of the parent's parameters message to the
        # target of the child that fills it in, a block's `name`.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The block's compiled descriptor set (`name_parameters_descriptors`),
        # when not a variant.
        "descriptors": attr.label(allow_single_file = [".binpb"]),
        # Raw parameter file (`.txtpb` or `.binpb`), for standalone tests that
        # do not pre-compile Stage 1 via `file_binary`.
        "file": attr.label(allow_single_file = [".txtpb", ".binpb"]),
        # Stage-1 compiled raw parameter file (`name_<pdk>_parameters_file_binary`).
        "file_binary": attr.label(providers = [_BlockProtoBinaryInfo]),
        # Whether the parent, or the variant, has no layout: a parent with
        # one must have children with layouts, and a variant's must be
        # whether its block has one (`has_layout`).
        "layoutless": attr.bool(),
        # Full proto name of the parameters message, when not a variant.
        "message": attr.string(),
        # Optional explicit output label (`<name>.binpb`), so targets can be
        # referenced as `:<name>.binpb` as well as `:<name>`.
        "out": attr.output(),
        "pdk": attr.string(mandatory = True),
        # What errors name: the block/variant and the process.
        "source": attr.string(mandatory = True),
        # Inline values on the process, as json.encode gives them.
        "values": attr.string(default = "{}"),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_merge_parameters": _MERGE_PARAMETERS,
    },
)

def _block_proto_binary_impl(ctx):
    if ctx.attr.block:
        info = _variant_block(ctx, ctx.attr.pdk)
        if ctx.attr.kind == "parameters":
            message = info.script.parameters_type
            descriptors = info.script.descriptors
        else:
            if not info.spec_data:
                fail("%s: %s has no spec_data, so it has no requirements message" % (ctx.label, info.block))
            message = info.spec_data.requirements_type
            descriptors = info.spec_data.descriptors
    elif ctx.attr.kind == "parameters":
        message = ctx.attr.message
        descriptors = ctx.file.descriptors
    else:
        data = ctx.attr.spec_data[LedareSpecDataInfo]
        message = data.requirements_type
        descriptors = data.descriptors

    src = ctx.file.src
    if src.extension == "binpb":
        ctx.actions.symlink(
            output = ctx.outputs.out,
            target_file = src,
        )
    else:
        binary_proto_action(
            ctx,
            src = src,
            out = ctx.outputs.out,
            message = message,
            descriptor_sets = depset([descriptors]),
            allow_partial = ctx.attr.allow_partial,
            allow_extensions = ctx.attr.allow_extensions,
        )
    return [
        DefaultInfo(
            files = depset([ctx.outputs.out]),
            data_runfiles = ctx.runfiles(files = [ctx.outputs.out]),
        ),
        _BlockProtoBinaryInfo(
            file = ctx.outputs.out,
            source_short_path = src.short_path,
        ),
    ]

# Stage-1 compiler for a block's or variant's raw `parameters_files` /
# `requirements_files` `.txtpb` overlay to deterministic `.binpb` via
# `tools/proto/binary_proto.bzl` (with `allow_partial = True` and
# `allow_extensions = True`); passes through `.binpb` inputs via symlink.
_block_proto_binary = rule(
    implementation = _block_proto_binary_impl,
    attrs = {
        "allow_extensions": attr.bool(default = True),
        "allow_partial": attr.bool(default = True),
        # For a variant: the base block's target (`LedareBlockInfo`), never the
        # variant's own `_block`.
        "block": attr.label(providers = [LedareBlockInfo]),
        "descriptors": attr.label(allow_single_file = [".binpb"]),
        "kind": attr.string(mandatory = True, values = ["parameters", "requirements"]),
        "layoutless": attr.bool(),
        "message": attr.string(),
        "out": attr.output(mandatory = True),
        "pdk": attr.string(),
        "source": attr.string(),
        "spec_data": attr.label(providers = [LedareSpecDataInfo]),
        "src": attr.label(mandatory = True, allow_single_file = [".txtpb", ".binpb"]),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
    },
)

def _schematic_circuit_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    files = [ctx.outputs.circuit, ctx.outputs.images]

    # A schematic file's circuit, from its front end's action and the finish's,
    # from the parameters in binary, programs in Rust that run no Python.
    out = script_circuit_actions(
        ctx,
        info,
        pdk,
        parameters = ctx.file.parameters_binary,
        pdk_descriptor = ctx.file.pdk_descriptor,
        front_ends = {
            ".schi": ctx.attr._schi_declarations[DefaultInfo].files_to_run,
            ".schi.star": ctx.attr._script_declarations[DefaultInfo].files_to_run,
        },
        finish = ctx.attr._finish[DefaultInfo].files_to_run,
        circuit = ctx.outputs.circuit,
        images = ctx.outputs.images,
    )
    groups = {"declarations": depset([out.declarations])}
    if out.scene:
        groups["scene"] = depset([out.scene])
    if out.symbol:
        groups["symbol"] = depset([out.symbol])
    return [
        DefaultInfo(files = depset(files), data_runfiles = ctx.runfiles(files = files)),
        _SchematicCircuitInfo(
            pdk = pdk,
            circuit = ctx.outputs.circuit,
            declarations = out.declarations,
            scene = out.scene,
            symbol = out.symbol,
        ),
        OutputGroupInfo(**groups),
    ]

# A block's or a variant's circuit on a process from its schematic file
# (`name_<pdk>_schematic_circuit.binpb`, a binary Package) and the images of
# its nets under its schematic's pairs (`name_<pdk>_net_images.binpb`, a
# binary NetImages), written by its front end's and finish's actions
# (script_circuit_actions in ledare/schematic/procedural/script.bzl), whose
# declarations (`name_<pdk>_declarations.binpb`) are its `declarations` output
# group.
_schematic_circuit = rule(
    implementation = _schematic_circuit_impl,
    attrs = {
        # The block's or the variant's `name` (`name_library`).
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "circuit": attr.output(mandatory = True),
        "images": attr.output(mandatory = True),
        "parameters_binary": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "pdk": attr.string(mandatory = True),
        "pdk_descriptor": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The finish's program and each kind's front end, which a schematic
        # file's actions run, the one of its extension (SCHEMATIC_KINDS).
        "_finish": attr.label(
            default = FINISH,
            executable = True,
            cfg = "exec",
        ),
        "_schi_declarations": attr.label(
            default = SCHEMATIC_KINDS[".schi"].front_end,
            executable = True,
            cfg = "exec",
        ),
        "_script_declarations": attr.label(
            default = SCHEMATIC_KINDS[".schi.star"].front_end,
            executable = True,
            cfg = "exec",
        ),
    },
)

def _schematic_render_impl(ctx):
    circ = ctx.attr.circuit[_SchematicCircuitInfo]
    if not circ.symbol:
        fail("%s: schematic rendering requires a schematic file (`.schi` or `.schi.star`) block (no Symbol produced for %s)" % (ctx.label, ctx.attr.circuit.label))
    info = ctx.attr.block[LedareBlockInfo]
    stem = ctx.label.name.removesuffix("_schematic_render")
    module = schematic_stem(info.script.file.basename)
    symbol_svg = ctx.actions.declare_file(stem + "_symbol.svg")
    symbol_png = ctx.actions.declare_file(stem + "_symbol.png")

    ctx.actions.run(
        executable = ctx.executable._schematic_svg,
        arguments = [
            "--symbol=" + circ.symbol.path,
            "--module=" + module,
            "--out=" + symbol_svg.path,
        ],
        inputs = [circ.symbol],
        outputs = [symbol_svg],
        mnemonic = "LedareSymbolSvg",
        progress_message = "Rendering symbol SVG of %{label}",
    )
    ctx.actions.run(
        executable = ctx.executable._schematic_png,
        arguments = [
            "--svg=" + symbol_svg.path,
            "--out=" + symbol_png.path,
        ],
        inputs = [symbol_svg],
        outputs = [symbol_png],
        mnemonic = "LedareSymbolPng",
        progress_message = "Rendering symbol PNG of %{label}",
    )
    if not circ.scene:
        outputs = [symbol_svg, symbol_png]
        return [
            DefaultInfo(files = depset(outputs), data_runfiles = ctx.runfiles(files = outputs)),
            OutputGroupInfo(
                symbol_svg = depset([symbol_svg]),
                symbol_png = depset([symbol_png]),
            ),
        ]

    schematic_svg = ctx.actions.declare_file(stem + "_schematic.svg")
    schematic_png = ctx.actions.declare_file(stem + "_schematic.png")
    ctx.actions.run(
        executable = ctx.executable._schematic_svg,
        arguments = [
            "--scene=" + circ.scene.path,
            "--out=" + schematic_svg.path,
        ],
        inputs = [circ.scene],
        outputs = [schematic_svg],
        mnemonic = "LedareSchematicSvg",
        progress_message = "Rendering schematic SVG of %{label}",
    )
    ctx.actions.run(
        executable = ctx.executable._schematic_png,
        arguments = [
            "--scene=" + circ.scene.path,
            "--out=" + schematic_png.path,
        ],
        inputs = [circ.scene],
        outputs = [schematic_png],
        mnemonic = "LedareSchematicPng",
        progress_message = "Rendering schematic PNG of %{label}",
    )
    outputs = [schematic_svg, schematic_png, symbol_svg, symbol_png]
    return [
        DefaultInfo(files = depset(outputs), data_runfiles = ctx.runfiles(files = outputs)),
        OutputGroupInfo(
            schematic_svg = depset([schematic_svg]),
            schematic_png = depset([schematic_png]),
            symbol_svg = depset([symbol_svg]),
            symbol_png = depset([symbol_png]),
        ),
    ]

# Manual render target (`name_<pdk>_schematic_render`) for a schematic file
# (`.schi` or `.schi.star`) block or variant: renders `<name>_<pdk>_symbol.svg`
# and `<name>_<pdk>_symbol.png` from the block's Symbol, and for `.schi` blocks
# also renders `<name>_<pdk>_schematic.svg` and `<name>_<pdk>_schematic.png`
# from its resolved Scene.
_schematic_render = rule(
    implementation = _schematic_render_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "circuit": attr.label(mandatory = True, providers = [_SchematicCircuitInfo]),
        "_schematic_png": attr.label(
            default = "//ledare/schematic/render:schematic_png",
            executable = True,
            cfg = "exec",
        ),
        "_schematic_svg": attr.label(
            default = "//ledare/schematic/render:schematic_svg",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _schematic_view_hierarchy(root_children, pdk):
    """Collects CLI arguments and input files for a view's child hierarchy on `pdk`.

    Walks `root_children` (dict from parameter field to `_BlockSchematicViewsInfo`)
    breadth-first, emitting each distinct child module once (`--module=<label>`)
    and each `(parent, field) -> child` edge (`--child` on root, `--module-child`
    on drawn child modules). Descends only into drawn children (those with a
    `scene` on `pdk`); a script or undrawn child gets `--module-reason` and adds
    no input files.
    """
    if not root_children:
        return struct(args = [], files = [])
    args = []
    files = []
    seen = {}
    queue = []
    for field, child in sorted(root_children.items()):
        args.append("--child=%s=%s" % (field, child.block))
        if child.block not in seen:
            seen[child.block] = True
            queue.append(child)

    # Starlark has no recursion: walk one level of the hierarchy per pass.
    for _ in range(100):
        if not queue:
            break
        next_queue = []
        for mod in queue:
            title = mod.block.rpartition(":")[2] or mod.block
            args.append("--module=" + mod.block)
            args.append("--module-title=" + title)
            view = mod.views.get(pdk)
            if view and view.scene:
                probe_group = "%s@%s" % (mod.block, pdk) if pdk else mod.block
                args.append("--module-scene=" + view.scene.path)
                args.append("--module-declarations=" + view.declarations.path)
                args.append("--module-schematic=" + mod.script.path)
                args.append("--module-probe-group=" + probe_group)
                files.extend([view.scene, view.declarations, mod.script])
                for field, grand in sorted(mod.children.items()):
                    args.append("--module-child=%s=%s" % (field, grand.block))
                    if grand.block not in seen:
                        seen[grand.block] = True
                        next_queue.append(grand)
            else:
                if mod.script and mod.script.basename.endswith(".schi.star"):
                    reason = "Cannot open: its schematic is a script (%s), which states no drawing." % mod.script.basename
                else:
                    reason = "Cannot open: it has no drawn schematic."
                args.append("--module-reason=" + reason)
        queue = next_queue
    if queue:
        fail("a block's schematic view hierarchy is nested more than 100 deep")
    return struct(args = args, files = files)

def _schematic_view_action_spec(info, circ, view_children):
    """CLI flags and input depset shared by `_schematic_view` and `_info_view`."""
    title = info.block.rpartition(":")[2] or info.block
    probe_group = "%s@%s" % (info.block, circ.pdk) if circ.pdk else info.block
    hierarchy = _schematic_view_hierarchy(view_children, circ.pdk)
    args = [
        "--scene=" + circ.scene.path,
        "--declarations=" + circ.declarations.path,
        "--schematic=" + info.script.file.path,
        "--title=" + title,
        "--pdk=" + circ.pdk,
        "--probe-group=" + probe_group,
    ] + hierarchy.args
    inputs = depset([circ.scene, circ.declarations, info.script.file] + hierarchy.files)
    return struct(args = args, inputs = inputs)

def _schematic_view_impl(ctx):
    circ = ctx.attr.circuit[_SchematicCircuitInfo]
    info = ctx.attr.block[LedareBlockInfo]
    if not circ.scene:
        script = info.script.file.basename
        if script.endswith(".schi.star"):
            why = "its schematic is a script, %s, which states no drawing: the view shows a drawn schematic, a `.schi` file. `%s` draws its symbol." % (script, ctx.label.name.removesuffix("_schematic_view") + "_schematic_render")
        else:
            why = "it has no drawn schematic, a `.schi` file, which the view shows"
        fail("%s: no schematic view of %s: %s (docs/schematic_format.md, \"The interactive view\")" % (ctx.label, info.block, why))
    stem = ctx.label.name
    page = ctx.actions.declare_file(stem + ".html")
    fragment = ctx.actions.declare_file(stem + "_fragment.html")
    view_children = ctx.attr.block[_BlockViewChildrenInfo].children if _BlockViewChildrenInfo in ctx.attr.block else {}
    spec = _schematic_view_action_spec(info, circ, view_children)
    for out, extra in [(page, []), (fragment, ["--fragment"])]:
        ctx.actions.run(
            executable = ctx.executable._schematic_view,
            arguments = spec.args + extra + ["--output=" + out.path],
            inputs = spec.inputs,
            outputs = [out],
            mnemonic = "LedareSchematicView",
            progress_message = "Writing the schematic view of %{label}" + (" as a fragment" if extra else ""),
        )
    return [
        DefaultInfo(files = depset([page]), data_runfiles = ctx.runfiles(files = [page])),
        OutputGroupInfo(fragment = depset([fragment])),
    ]

# Manual view target (`name_<pdk>_schematic_view`) for a drawn schematic's
# (`.schi`) block or variant: an interactive page of its schematic,
# `name_<pdk>_schematic_view.html`, to point at, select in, pan and zoom,
# beside its intents (and to descend into any drawn child blocks and navigate
# back up), and in its `fragment` output group the view alone,
# `name_<pdk>_schematic_view_fragment.html`, for a page that holds several
# (ledare/view/schematic; docs/schematic_format.md, "The interactive view").
# It reads the variant's scene, declarations and `.schi` file (and transitively
# those of its drawn children via `_BlockViewChildrenInfo`, never through
# `_BlockCircuitsInfo`). A script's block, or a variant of one, fails analysis,
# naming why: a script states no drawing.
_schematic_view = rule(
    implementation = _schematic_view_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "circuit": attr.label(mandatory = True, providers = [_SchematicCircuitInfo]),
        "_schematic_view": attr.label(
            default = "//ledare/view/schematic:schematic_view",
            executable = True,
            cfg = "exec",
        ),
    },
)

_BlockParametersViewInfo = provider(
    doc = "View-only metadata for `_parameters_view` (carries no target or file dependencies on `_block`).",
    fields = {
        "block": "Display block or variant target label, e.g. `//blocks/strongarm:strongarm_four_tracks`.",
        "children": "Dict from parameter field name to child's `_BlockParametersViewInfo`.",
        "id": "Repository-qualified canonical Bazel label (`str(ctx.label)`) used as the unique manifest node key.",
        "name": "Short target name, e.g. `strongarm_four_tracks`.",
        "parameters_type": "Full proto message name of the block's parameters, or empty string if undeclared.",
        "raw_parameters_values": "Dict from PDK name to JSON-encoded inline `parameters` dict, if any.",
        "raw_requirements_values": "Dict from PDK name to JSON-encoded inline `requirements` dict, if any.",
        "requirements_type": "Full proto message name of the block's requirements, or empty string if the block has no spec.",
        "variant_of": "The base block or variant's `_BlockParametersViewInfo` for a `ledare_variant`, else None.",
    },
)

_ParametersViewBinariesInfo = provider(
    doc = "View-only compiled `.binpb` files gathered for `_parameters_view` across ancestors and children without adding dependencies to `_block`.",
    fields = {
        "nodes": "Dict from canonical `_block` label id (`str(target.label)`) to a struct of per-PDK compiled `.binpb` files and raw source short paths.",
    },
)

def _parameters_view_binaries_impl(target, ctx):
    if LedareBlockInfo not in target or _BlockParametersViewInfo not in target:
        return []

    nodes = {}
    for attr_name in ("deps", "children"):
        for dep in _attr_targets(ctx.rule.attr, attr_name):
            if _ParametersViewBinariesInfo in dep:
                nodes.update(dep[_ParametersViewBinariesInfo].nodes)

    info = target[LedareBlockInfo]
    pv = target[_BlockParametersViewInfo]

    parameters_binary = {}
    requirements_binary = {}
    raw_parameters_binary = {}
    raw_parameters_short = {}
    raw_requirements_binary = {}
    raw_requirements_short = {}

    for pdk in info.processes:
        merged_p = info.parameters_files.get(pdk)
        if merged_p != None:
            parameters_binary[pdk] = merged_p
        p_dep = ctx.rule.attr.parameters_files.get(pdk)
        if p_dep != None and _BuiltProtoInfo in p_dep and p_dep[_BuiltProtoInfo].raw_file != None:
            raw_parameters_binary[pdk] = p_dep[_BuiltProtoInfo].raw_file
            raw_parameters_short[pdk] = p_dep[_BuiltProtoInfo].raw_short_path

        merged_r = info.requirements_files.get(pdk)
        if merged_r != None:
            requirements_binary[pdk] = merged_r
        r_dep = ctx.rule.attr.requirements_files.get(pdk)
        if r_dep != None and _BuiltProtoInfo in r_dep and r_dep[_BuiltProtoInfo].raw_file != None:
            raw_requirements_binary[pdk] = r_dep[_BuiltProtoInfo].raw_file
            raw_requirements_short[pdk] = r_dep[_BuiltProtoInfo].raw_short_path

    nodes[pv.id] = struct(
        parameters_binary = parameters_binary,
        requirements_binary = requirements_binary,
        raw_parameters_binary = raw_parameters_binary,
        raw_parameters_short = raw_parameters_short,
        raw_requirements_binary = raw_requirements_binary,
        raw_requirements_short = raw_requirements_short,
    )
    return [_ParametersViewBinariesInfo(nodes = nodes)]

# View-only aspect attached exclusively to `_parameters_view.block` that
# collects ancestor (`variant_of`) and child merged `.binpb` files and Stage-1
# compiled raw `.binpb` overlays without adding dependencies to `_block`.
_parameters_view_binaries = aspect(
    implementation = _parameters_view_binaries_impl,
    attr_aspects = ["deps", "children"],
)

_ProtoSourcesInfo = provider(
    doc = "Per-schema protobuf closures gathered for `_parameters_view`, keeping parameter and requirement schemas separate.",
    fields = {
        "param_schemas": "Depset of immutable schema structs from `deps` and `children` (never `spec_data`).",
        "req_schemas": "Depset of immutable schema structs from `spec_data`, `descriptors`, and `deps` (never `children`).",
    },
)

def _attr_targets(rule_attr, attr_name):
    val = getattr(rule_attr, attr_name, None)
    if val == None:
        return []
    if type(val) == "list":
        return val
    if type(val) == "dict":
        return val.values()
    return [val]

def _proto_sources_impl(target, ctx):
    if ProtoInfo in target:
        pi = target[ProtoInfo]
        schema = struct(
            proto_paths = tuple(pi.transitive_proto_path.to_list()),
            sets = tuple(pi.transitive_descriptor_sets.to_list()),
            sources = tuple(pi.transitive_sources.to_list()),
        )
        own = depset([schema])
        return [_ProtoSourcesInfo(param_schemas = own, req_schemas = own)]

    param_schemas = []
    req_schemas = []
    for attr_name in ("deps", "children"):
        for dep in _attr_targets(ctx.rule.attr, attr_name):
            if _ProtoSourcesInfo in dep:
                param_schemas.append(dep[_ProtoSourcesInfo].param_schemas)
    for attr_name in ("deps", "spec_data", "descriptors"):
        for dep in _attr_targets(ctx.rule.attr, attr_name):
            if _ProtoSourcesInfo in dep:
                req_schemas.append(dep[_ProtoSourcesInfo].req_schemas)
    return [_ProtoSourcesInfo(
        param_schemas = depset(transitive = param_schemas),
        req_schemas = depset(transitive = req_schemas),
    )]

# View-only aspect collecting per-`proto_library` schema closures (descriptor
# sets, canonical import roots, and `.proto` sources), kept separated between
# parameters (`deps` + `children`) and requirements (`spec_data` + `deps`) so
# independent schemas sharing an import path (e.g. a child's spec-only proto)
# never shadow each other, without altering any non-view action's inputs or
# cache keys.
_proto_sources = aspect(
    implementation = _proto_sources_impl,
    attr_aspects = ["deps", "spec_data", "descriptors", "children"],
)

def _canonical_proto_source(src):
    """Returns `(import_path, import_root)` for `src` matching Bazel's `proto_library`.

    Uses `proto_common.get_import_path` so local sources, generated sources,
    external-repository sources (including unprefixed generated external
    protos), and `_virtual_imports` (`strip_import_prefix` / `import_prefix`)
    all resolve to the exact import name and `-I` directory that `proto_library`
    uses.
    """
    import_path = proto_common.get_import_path(src)
    suffix = "/" + import_path
    if src.path.endswith(suffix):
        return import_path, src.path[:-len(suffix)]
    return import_path, "."

def _encode_collect_schemas(raw_schemas, well_known_roots, extra_descriptor_sets, schema_inputs):
    """Encodes per-`ProtoInfo` schema closures as `CollectSchema` structs."""
    encoded = []
    seen_keys = {}
    covered_sets = {}
    for s in raw_schemas:
        roots_map = {r: None for r in well_known_roots}
        for root_dir in s.proto_paths:
            roots_map[root_dir or "."] = None
        proto_files = []
        seen_imports = {}
        for src in s.sources:
            import_path, import_root = _canonical_proto_source(src)
            if import_path.startswith("google/protobuf/"):
                continue
            roots_map[import_root] = None
            if import_path not in seen_imports:
                seen_imports[import_path] = True
                schema_inputs.append(src)
                proto_files.append(import_path)
        ds_paths = []
        for ds in s.sets:
            schema_inputs.append(ds)
            ds_paths.append(ds.path)
            covered_sets[ds.path] = True

        # Match proto_common: list more-specific `-I` directories before shorter
        # prefixes (e.g. `bazel-out/.../bin/external/ext+` before
        # `bazel-out/.../bin`) and keep `.` last so shorter roots cannot shadow
        # canonical repo or virtual-import paths.
        ordered_roots = sorted(
            [r for r in roots_map.keys() if r != "."],
            key = lambda r: (-r.count("/"), -len(r), r),
        ) + ["."]
        key = (tuple(ds_paths), tuple(ordered_roots), tuple(proto_files))
        if key in seen_keys:
            continue
        seen_keys[key] = True
        encoded.append(struct(
            descriptor_sets = ds_paths,
            proto_roots = ordered_roots,
            proto_files = proto_files,
        ))
    for ds in extra_descriptor_sets:
        if ds.path in covered_sets:
            continue
        schema_inputs.append(ds)
        encoded.append(struct(
            descriptor_sets = [ds.path],
            proto_roots = sorted(well_known_roots) + ["."],
            proto_files = [],
        ))
    return encoded

def _parameters_view_hierarchy(root_pv, root_info, pdk):
    """Collects CLI arguments and input files for `_parameters_view`'s child hierarchy on `pdk`.

    Walks `(root_pv, root_info)` breadth-first using `_BlockParametersViewInfo`
    for canonical module keys (`node.id`) and `LedareBlockInfo.children` for
    each child's already-built elaborated circuit protobuf (`child.circuits[pdk]`
    from `_BlockCircuitsInfo`) and drawn `.schi` file (`child.info.script.file`).
    Emits each distinct child module once (`--module=<id>`) plus each
    `(parent, field) -> child` edge (`--child` on root, `--module-child` on
    child modules), without adding any view-only sibling dependencies to `_block`.
    """
    if not root_pv.children:
        return struct(args = [], files = [])
    root_edges = []
    seen = {}
    order = []
    scripts_by_id = {}
    circuits_by_id = {}
    edges_by_id = {}

    # Starlark has no recursion: walk one level of the hierarchy per pass
    # (root at pass 0, plus up to 100 nested child levels).
    queue = [(root_pv, root_info, True)]
    for _ in range(101):
        if not queue:
            break
        next_queue = []
        for cur_pv, cur_info, is_root in queue:
            target_edges = root_edges if is_root else edges_by_id[cur_pv.id]
            flag_prefix = "--child=" if is_root else "--module-child="
            for field, child_pv in sorted(cur_pv.children.items()):
                target_edges.append("%s%s=%s" % (flag_prefix, field, child_pv.id))
                child_struct = cur_info.children.get(field) if cur_info != None else None
                if child_struct != None:
                    circ = child_struct.circuits.get(pdk)
                    if circ != None:
                        circuits_by_id[child_pv.id] = circ
                    if child_struct.info.script.file.basename.endswith(".schi"):
                        scripts_by_id[child_pv.id] = child_struct.info.script.file
                if child_pv.id not in seen:
                    seen[child_pv.id] = True
                    order.append(child_pv.id)
                    edges_by_id[child_pv.id] = []
                    next_queue.append((child_pv, child_struct.info if child_struct != None else None, False))
        queue = next_queue
    if queue:
        fail("a block's parameters view hierarchy is nested more than 100 deep")

    args = list(root_edges)
    files = []
    for mod_id in order:
        args.append("--module=" + mod_id)
        circ = circuits_by_id.get(mod_id)
        if circ != None:
            args.append("--module-circuit=" + circ.path)
            files.append(circ)
        sch = scripts_by_id.get(mod_id)
        if sch != None:
            args.append("--module-schematic=" + sch.path)
            files.append(sch)
        args.extend(edges_by_id[mod_id])
    return struct(args = args, files = files)

def _parameters_view_impl(ctx):
    root = ctx.attr.block[_BlockParametersViewInfo]
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    stem = ctx.label.name

    # Walk variant bases and child blocks iteratively (Starlark has no recursion)
    # keyed by repository-qualified `node.id` so same-named targets in different
    # repositories never collide, and gather all compiled binary proto inputs.
    # Requirements belong only to `root` and its `variant_of` chain; children do
    # not pull their requirements into a parent's `parameters_view`.
    if not root.parameters_type:
        fail("%s: %s has no declared parameters_type" % (ctx.label, root.block))
    root_chain = {}
    cur = root
    for _ in range(100):
        if cur == None or cur.id in root_chain:
            break
        root_chain[cur.id] = True
        cur = cur.variant_of
    aspect_nodes = ctx.attr.block[_ParametersViewBinariesInfo].nodes
    seen = {root.id: True}
    queue = [root]
    node_structs = []
    data_inputs = []
    for _ in range(100):
        if not queue:
            break
        next_queue = []
        for node in queue:
            include_reqs = node.id in root_chain
            if node.id == root.id:
                p_bin = ctx.file.parameters_binary
                r_bin = ctx.file.requirements_binary if include_reqs else None
                raw_p_info = ctx.attr.raw_parameters_binary[_BlockProtoBinaryInfo] if ctx.attr.raw_parameters_binary else None
                raw_p_bin = raw_p_info.file if raw_p_info else None
                raw_p_short = raw_p_info.source_short_path if raw_p_info else None
                raw_r_info = ctx.attr.raw_requirements_binary[_BlockProtoBinaryInfo] if include_reqs and ctx.attr.raw_requirements_binary else None
                raw_r_bin = raw_r_info.file if raw_r_info else None
                raw_r_short = raw_r_info.source_short_path if raw_r_info else None
            else:
                node_bins = aspect_nodes.get(node.id)
                if node_bins == None:
                    fail("%s: missing compiled binary inputs for %s" % (ctx.label, node.block))
                p_bin = node_bins.parameters_binary.get(pdk)
                r_bin = node_bins.requirements_binary.get(pdk) if include_reqs else None
                raw_p_bin = node_bins.raw_parameters_binary.get(pdk)
                raw_p_short = node_bins.raw_parameters_short.get(pdk)
                raw_r_bin = node_bins.raw_requirements_binary.get(pdk) if include_reqs else None
                raw_r_short = node_bins.raw_requirements_short.get(pdk) if include_reqs else None
            if p_bin == None:
                fail("%s: %s has no binary parameters on %s" % (ctx.label, node.block, pdk))
            raw_p_vals = node.raw_parameters_values.get(pdk)
            raw_r_vals = node.raw_requirements_values.get(pdk) if include_reqs else None

            data_inputs.append(p_bin)
            if r_bin != None:
                data_inputs.append(r_bin)
            if raw_p_bin != None:
                data_inputs.append(raw_p_bin)
            if raw_r_bin != None:
                data_inputs.append(raw_r_bin)

            node_fields = {
                "block": node.block,
                "id": node.id,
                "name": node.name,
                "parameters_binary": p_bin.path,
            }
            if node.parameters_type:
                node_fields["parameters_type"] = node.parameters_type
            if r_bin != None:
                node_fields["requirements_binary"] = r_bin.path
            if include_reqs and node.requirements_type:
                node_fields["requirements_type"] = node.requirements_type
            if raw_p_bin != None:
                node_fields["raw_parameters_binary"] = raw_p_bin.path
                node_fields["raw_parameters_short"] = raw_p_short or raw_p_bin.short_path
            if raw_p_vals and raw_p_vals != "{}":
                node_fields["raw_parameters_json"] = raw_p_vals
            if raw_r_bin != None:
                node_fields["raw_requirements_binary"] = raw_r_bin.path
                node_fields["raw_requirements_short"] = raw_r_short or raw_r_bin.short_path
            if raw_r_vals and raw_r_vals != "{}":
                node_fields["raw_requirements_json"] = raw_r_vals
            if node.variant_of != None:
                node_fields["variant_of"] = node.variant_of.id
            if node.children:
                node_fields["children"] = [
                    struct(field = field, block = ch.id)
                    for field, ch in sorted(node.children.items())
                ]
            node_structs.append(struct(**node_fields))

            if node.variant_of != None and node.variant_of.id not in seen:
                seen[node.variant_of.id] = True
                next_queue.append(node.variant_of)
            for _, ch in sorted(node.children.items()):
                if ch.id not in seen:
                    seen[ch.id] = True
                    next_queue.append(ch)
        queue = next_queue
    if queue:
        fail("%s: block hierarchy is nested more than 100 deep" % ctx.label)

    # Preserve each `proto_library`'s own descriptor sets, `-I` roots, and
    # `.proto` import paths, separated between parameter schemas (`deps` +
    # `children`) and requirement schemas (`spec_data` + `deps`), so independent
    # schemas sharing an import path never shadow one another.
    proto_info = ctx.attr.block[_ProtoSourcesInfo]
    well_known = ctx.files._well_known
    well_known_roots_map = {}
    for f in well_known:
        if "/google/protobuf/" in f.path:
            well_known_roots_map[f.path[:f.path.index("/google/protobuf/")]] = None
    well_known_roots = sorted(well_known_roots_map.keys())
    extra_req_sets = [info.spec_data.descriptors] if (info.spec_data != None and info.spec_data.descriptors != None) else []
    schema_inputs = []
    parameter_schemas = _encode_collect_schemas(
        proto_info.param_schemas.to_list(),
        well_known_roots,
        [],
        schema_inputs,
    )
    requirement_schemas = _encode_collect_schemas(
        proto_info.req_schemas.to_list(),
        well_known_roots,
        extra_req_sets,
        schema_inputs,
    )

    manifest_txtpb = ctx.actions.declare_file(stem + "_manifest.txtpb")
    manifest_struct = struct(
        root = root.id,
        pdk = pdk,
        nodes = node_structs,
        parameter_schemas = parameter_schemas,
        requirement_schemas = requirement_schemas,
    )
    ctx.actions.write(
        output = manifest_txtpb,
        content = (
            "# proto-file: ledare/view/parameters/collect_manifest.proto\n" +
            "# proto-message: ledare.view.parameters.CollectManifest\n\n" +
            proto.encode_text(manifest_struct)
        ),
    )
    manifest_binpb = ctx.actions.declare_file(stem + "_manifest.binpb")
    binary_proto_action(
        ctx,
        src = manifest_txtpb,
        out = manifest_binpb,
        message = "ledare.view.parameters.CollectManifest",
        descriptor_sets = ctx.attr._collect_manifest_proto[ProtoInfo].transitive_descriptor_sets,
    )

    data_file = ctx.actions.declare_file(stem + "_data.binpb")
    data_args = [
        "--manifest=" + manifest_binpb.path,
        "--out=" + data_file.path,
        "--protoc=" + ctx.executable._protoc.path,
    ]
    single_cpu_action(
        ctx,
        runner = ctx.attr._collect_data[DefaultInfo].files_to_run,
        args = data_args,
        inputs = depset([manifest_binpb] + data_inputs + schema_inputs + well_known).to_list(),
        tools = [ctx.attr._protoc[DefaultInfo].files_to_run],
        outputs = [data_file],
        mnemonic = "LedareParametersViewData",
        progress_message = "Collecting parameters view data of %{label}",
    )

    # Pass the elaborated root circuit protobuf, drawn root `.schi` (if any),
    # and the child hierarchy's already-built elaborated circuits and drawn
    # `.schi` files (from `LedareBlockInfo.children` + `_BlockParametersViewInfo`).
    probe_group = "%s@%s" % (root.block, pdk) if pdk else root.block
    hierarchy = _parameters_view_hierarchy(root, info, pdk)
    render_args = [
        "--data=" + data_file.path,
        "--pdk-descriptor=" + ctx.file.pdk_descriptor.path,
        "--probe-group=" + probe_group,
    ]
    render_inputs = [data_file, ctx.file.pdk_descriptor]
    if ctx.attr.circuit != None:
        circ_file = ctx.attr.circuit[_SchematicCircuitInfo].circuit
        render_args.append("--circuit=" + circ_file.path)
        render_inputs.append(circ_file)
    if info.script.file.basename.endswith(".schi"):
        render_args.append("--schematic=" + info.script.file.path)
        render_inputs.append(info.script.file)
    render_args.extend(hierarchy.args)
    render_inputs.extend(hierarchy.files)
    render_inputs = depset(render_inputs).to_list()

    page = ctx.actions.declare_file(stem + ".html")
    fragment = ctx.actions.declare_file(stem + "_fragment.html")
    for out, extra, mnemonic in [
        (page, [], "LedareParametersView"),
        (fragment, ["--fragment"], "LedareParametersViewFragment"),
    ]:
        single_cpu_action(
            ctx,
            runner = ctx.attr._parameters_view[DefaultInfo].files_to_run,
            args = render_args + extra + ["--output=" + out.path],
            inputs = render_inputs,
            outputs = [out],
            mnemonic = mnemonic,
            progress_message = "Rendering parameters view of %{label}" + (" as a fragment" if extra else ""),
        )
    return [
        DefaultInfo(files = depset([page]), data_runfiles = ctx.runfiles(files = [page])),
        OutputGroupInfo(
            data = depset([data_file]),
            fragment = depset([fragment]),
        ),
    ]

# Manual view target (`name_<pdk>_parameters_view`) for any block or variant:
# an interactive HTML page of its effective parameters and requirements
# (`name_<pdk>_parameters_view.html`), plus its composable fragment in the
# `fragment` output group (`name_<pdk>_parameters_view_fragment.html`) and
# binary `ParametersViewData` in `data`. Works on every block and variant
# (with or without layout, spec, or drawn schematic) and links no judging
# library.
_parameters_view = rule(
    implementation = _parameters_view_impl,
    attrs = {
        "block": attr.label(
            mandatory = True,
            providers = [LedareBlockInfo, _BlockParametersViewInfo],
            aspects = [_proto_sources, _parameters_view_binaries],
        ),
        "circuit": attr.label(providers = [_SchematicCircuitInfo]),
        "parameters_binary": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "pdk": attr.string(mandatory = True),
        "pdk_descriptor": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "raw_parameters_binary": attr.label(providers = [_BlockProtoBinaryInfo]),
        "raw_requirements_binary": attr.label(providers = [_BlockProtoBinaryInfo]),
        "requirements_binary": attr.label(allow_single_file = [".binpb"]),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_collect_data": attr.label(
            default = "//ledare/view/parameters:collect_data",
            executable = True,
            cfg = "exec",
        ),
        "_collect_manifest_proto": attr.label(
            default = "//ledare/view/parameters:collect_manifest_proto",
            providers = [ProtoInfo],
        ),
        "_parameters_view": attr.label(
            default = "//ledare/view/parameters:parameters_view",
            executable = True,
            cfg = "exec",
        ),
        "_protoc": attr.label(
            default = "@protobuf//:protoc",
            executable = True,
            cfg = "exec",
        ),
        "_well_known": attr.label_list(
            default = [
                "@protobuf//:descriptor_proto_srcs",
                "@protobuf//:well_known_type_protos",
            ],
            allow_files = [".proto"],
        ),
    },
)

_BenchScenesInfo = provider(
    doc = "The directory of resolved `Scene` protos (`<fixture>.scene.binpb`) for a block's bench fixtures on one PDK.",
    fields = {
        "pdk": "The process name.",
        "scenes_dir": "Tree artifact directory containing `<fixture>.scene.binpb` files (empty if the bench declares no fixtures).",
    },
)

def _bench_scenes_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    circ = ctx.attr.circuit[_SchematicCircuitInfo]
    if not info.spec_data:
        fail("%s: %s has no spec_data, so it has no bench scenes" % (ctx.label, info.block))
    out_dir = ctx.actions.declare_directory(ctx.label.name)
    args = [
        "--bench=" + info.spec_data.bench.path,
        "--circuit=" + circ.circuit.path,
        "--out-dir=" + out_dir.path,
        "--name=" + info.spec_data.bench.short_path,
    ]
    inputs = [info.spec_data.bench, circ.circuit]
    if circ.symbol:
        args.append("--symbol=" + circ.symbol.path)
        inputs.append(circ.symbol)
    single_cpu_action(
        ctx,
        runner = ctx.attr._bench_scenes[DefaultInfo].files_to_run,
        args = args,
        inputs = inputs,
        outputs = [out_dir],
        mnemonic = "LedareBenchScenes",
        progress_message = "Checking bench fixture scenes of %{label}",
    )
    return [
        DefaultInfo(files = depset([out_dir]), data_runfiles = ctx.runfiles(files = [out_dir])),
        _BenchScenesInfo(scenes_dir = out_dir, pdk = ctx.attr.pdk),
    ]

# Checks every fixture's picture in a block's `.bench` file against its
# schematic circuit (and optional symbol) on one PDK, writing
# `<fixture>.scene.binpb` files into a directory artifact (empty when the bench
# declares no fixtures).
_bench_scenes = rule(
    implementation = _bench_scenes_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "circuit": attr.label(mandatory = True, providers = [_SchematicCircuitInfo]),
        "pdk": attr.string(mandatory = True),
        "_bench_scenes": attr.label(
            default = "//ledare/spec/format:bench_scenes",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _bench_render_impl(ctx):
    scenes = ctx.attr.scenes[_BenchScenesInfo]
    out_dir = ctx.actions.declare_directory(ctx.label.name)
    single_cpu_action(
        ctx,
        runner = ctx.attr._bench_render[DefaultInfo].files_to_run,
        args = [
            "--scenes-dir=" + scenes.scenes_dir.path,
            "--out-dir=" + out_dir.path,
        ],
        inputs = [scenes.scenes_dir],
        outputs = [out_dir],
        mnemonic = "LedareBenchRender",
        progress_message = "Rendering bench fixtures of %{label}",
    )
    return [
        DefaultInfo(files = depset([out_dir]), data_runfiles = ctx.runfiles(files = [out_dir])),
    ]

# Manual render target (`name_<pdk>_bench_render`) for a block's bench
# fixtures: renders `<fixture>.svg` and `<fixture>.png` for every fixture in
# `<name>_<pdk>_bench_scenes`. Fails cleanly if the bench declares no fixtures.
_bench_render = rule(
    implementation = _bench_render_impl,
    attrs = {
        "scenes": attr.label(mandatory = True, providers = [_BenchScenesInfo]),
        "_bench_render": attr.label(
            default = "//ledare/spec/format:bench_render",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _bench_view_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    data = info.spec_data
    if not data:
        fail("%s: %s has no spec of data, so it has no bench view" % (ctx.label, info.block))
    circ = ctx.attr.circuit[_SchematicCircuitInfo]
    scenes = ctx.attr.scenes[_BenchScenesInfo]

    # Its requirements in binary, compiled from `name_<pdk>_requirements` by
    # `name_<pdk>_requirements_binary` (`binary_proto`).
    requirements = ctx.file.requirements_binary
    out = ctx.outputs
    block = ctx.label.name.removesuffix(ctx.attr.suffix).removesuffix("_" + pdk)
    checked = _view_checks(ctx)
    args = [
        "--bench=" + data.bench.path,
        "--spec=" + data.spec.path,
        "--bench-name=" + data.bench.short_path,
        "--spec-name=" + data.spec.short_path,
        "--descriptors=" + data.descriptors.path,
        "--parameters-type=" + data.parameters_type,
        "--requirements-type=" + data.requirements_type,
    ] + ["--type=%s=%s" % (found.name, found.description.path) for found in data.types] + [
        "--circuit=" + circ.circuit.path,
        "--parameters=" + ctx.file.parameters_binary.path,
        "--requirements=" + requirements.path,
        "--pdk-descriptor=" + ctx.file.pdk_descriptor.path,
        "--scenes-dir=" + scenes.scenes_dir.path,
        "--block=" + block,
        "--pdk=" + pdk,
        # The block's views' probe group, as its schematic view's, in which
        # the fixtures' views tell and follow the page's selection.
        "--probe-group=%s@%s" % (info.block, pdk),
        "--output=" + out.html.path,
        "--summary=" + out.summary.path,
        "--data=" + out.data.path,
    ] + checked.args + unsimulated_arguments(info.unsimulated)

    # The block's own drawn scene, of a `.schi` block, on which a spec
    # view's line shows its calls' operating points; with its declarations,
    # its `.schi` file and its drawn children's, which the schematic view's
    # provider gives (`_BlockViewChildrenInfo`, read by the views' rules
    # alone), its levels, which the page holds once and its fixtures'
    # blocks under test open: the view's own inputs, which no check reads.
    scene = []
    if circ.scene:
        view_children = ctx.attr.block[_BlockViewChildrenInfo].children if _BlockViewChildrenInfo in ctx.attr.block else {}
        hierarchy = _schematic_view_hierarchy(view_children, pdk)
        scene = [circ.scene, circ.declarations, info.script.file] + hierarchy.files
        args += [
            "--block-scene=" + circ.scene.path,
            "--block-declarations=" + circ.declarations.path,
            "--block-schematic=" + info.script.file.path,
            "--block-title=" + (info.block.rpartition(":")[2] or info.block),
        ] + hierarchy.args

    # The layout's view alone, the `fragment` of its `name_<pdk>_gds_view`,
    # which a line that reads the layout shows under its "Layout" tab.
    layout = []
    if getattr(ctx.attr, "layout_view", None):
        layout = ctx.attr.layout_view[OutputGroupInfo].fragment.to_list()
        args += ["--layout=" + found.path for found in layout]
    inputs = [
        data.bench,
        data.spec,
        data.descriptors,
        circ.circuit,
        ctx.file.parameters_binary,
        requirements,
        ctx.file.pdk_descriptor,
        scenes.scenes_dir,
    ] + [found.description for found in data.types] + checked.inputs + layout + scene
    single_cpu_action(
        ctx,
        runner = ctx.attr._bench_view[DefaultInfo].files_to_run,
        args = args,
        inputs = inputs,
        outputs = [out.html, out.summary, out.data],
        mnemonic = "LedareBenchView",
        progress_message = "Writing the view of the bench and spec of %{label}",
    )

    # The view alone, for a page that holds several (e.g. ledare/view/tabs),
    # in the `fragment` output group: an action of its own, which runs only
    # where a build asks for it, leaving the page action's cache key intact.
    view_args = [
        arg
        for arg in args
        if not arg.startswith("--output=") and
           not arg.startswith("--summary=") and
           not arg.startswith("--data=")
    ]
    fragment = ctx.actions.declare_file(ctx.label.name + "_fragment.html")
    single_cpu_action(
        ctx,
        runner = ctx.attr._bench_view[DefaultInfo].files_to_run,
        args = view_args + [
            "--fragment",
            "--output=" + fragment.path,
        ],
        inputs = inputs,
        outputs = [fragment],
        mnemonic = "LedareBenchViewFragment",
        progress_message = "Writing the view of the bench and spec of %{label} as a fragment",
    )
    output_groups = {
        "data": depset([out.data]),
        "fragment": depset([fragment]),
        "summary": depset([out.summary]),
    }

    # For spec views (which carry simulation results), separate opt-in actions
    # that run only when requested, leaving the default page action untouched:
    # - `saved_curves`: also keeps saved simulator vectors beside each call's
    #   type figure (`--saved-curves`);
    # - `all_curves`: lifts the per-check size budget so every condition keeps
    #   its curves, figures, operating points and member samples (`--all-curves`).
    if getattr(ctx.attr, "schematic_report", None):
        saved_curves = ctx.actions.declare_file(ctx.label.name + "_saved_curves.html")
        single_cpu_action(
            ctx,
            runner = ctx.attr._bench_view[DefaultInfo].files_to_run,
            args = view_args + [
                "--saved-curves",
                "--output=" + saved_curves.path,
            ],
            inputs = inputs,
            outputs = [saved_curves],
            mnemonic = "LedareBenchViewSavedCurves",
            progress_message = "Writing the view of the bench and spec of %{label} with saved curves",
        )
        output_groups["saved_curves"] = depset([saved_curves])

        all_curves = ctx.actions.declare_file(ctx.label.name + "_all_curves.html")
        single_cpu_action(
            ctx,
            runner = ctx.attr._bench_view[DefaultInfo].files_to_run,
            args = view_args + [
                "--all-curves",
                "--output=" + all_curves.path,
            ],
            inputs = inputs,
            outputs = [all_curves],
            mnemonic = "LedareBenchViewAllCurves",
            progress_message = "Writing the view of the bench and spec of %{label} with all curves",
        )
        output_groups["all_curves"] = depset([all_curves])
    return [
        DefaultInfo(files = depset([out.html]), data_runfiles = ctx.runfiles(files = [out.html])),
        OutputGroupInfo(**output_groups),
    ]

def _view_checks(ctx):
    """The flags and inputs of the spec checks whose results a view shows.

    Each check's reports, its shards' textprotos, compiled to binary as
    `binary_proto` compiles them (`_compiled_reports`), its pool's
    extractions, `RunnerPoolInfo`'s
    `extracted`, after layout its `block_under_test`, and its pool's last
    plan and results, `SimulationsInfo`'s:
    `schematic`'s, before layout, and `postlayout`'s, after it, where the
    rule names them.
    """
    args = []
    inputs = []
    for check in ("schematic", "postlayout"):
        report = getattr(ctx.attr, check + "_report", None)
        pool = getattr(ctx.attr, check + "_simulations", None)
        if not report:
            continue
        for binary in _compiled_reports(ctx, check, report[DefaultInfo].files.to_list()):
            args.append("--report=%s=%s" % (check, binary.path))
            inputs.append(binary)
        extracted = pool[RunnerPoolInfo].extracted
        args.append("--calls=%s=%s" % (check, extracted.path))
        inputs.append(extracted)

        # After layout, the block under test as the pool placed it, whose
        # places name each extracted card's schematic device, which the
        # view joins its operating points by.
        if check == "postlayout":
            dut = pool[RunnerPoolInfo].block_under_test
            args.append("--block-under-test=%s=%s" % (check, dut.path))
            inputs.append(dut)

        # The pool's last plan and its stages' results with the PDK's
        # models, of which the view draws its calls' curves; the view's own
        # inputs alone, which no check's action reads.
        simulations = pool[SimulationsInfo]
        args.append("--plan=%s=%s" % (check, simulations.manifest.path))
        inputs.append(simulations.manifest)

        # Its first round's compile inputs, each type's, which record the
        # condition that each call ran at, its measurement's own where it
        # sets one, which the view names its operating points by.
        for compile_inputs in pool[RunnerPoolInfo].first_inputs.values():
            args.append("--first=%s=%s" % (check, compile_inputs.path))
            inputs.append(compile_inputs)
        for results in simulations.results:
            args.append("--results=%s=%s" % (check, results.path))
            inputs.append(results)
        for figures in _view_figures(ctx, check, pool):
            args.append("--figures=%s=%s" % (check, figures.path))
            inputs.append(figures)
    return struct(args = args, inputs = inputs)

def _view_figures(ctx, check, pool):
    """The figures that the types that show give of a check's calls.

    The view's own actions, which no check runs: figure_requests writes
    each type's show calls from the pool's last plan, its first round's
    calls, its results and its extractions, as the runner's `extract`
    reads them, an empty file of a type that doesn't show; and each type's
    program answers its own, which the answering tool doesn't start of an
    empty file (decisions/specs.md, "A measurement type shows the figure
    that it judges, ..."). A spec without measurement types has no figures,
    so no action is declared and an empty list is returned.

    Returns:
      The Files of the types' responses.
    """
    data = ctx.attr.block[LedareBlockInfo].spec_data
    if not data.types:
        return []
    runner = pool[RunnerPoolInfo]
    simulations = pool[SimulationsInfo]
    prefix = "%s_%s_figures/" % (ctx.label.name, check)
    requests = {
        found.name: ctx.actions.declare_file(prefix + found.name + "_requests.binpb")
        for found in data.types
    }
    plan_args = [
        "--plans=%d=%s" % (s + 1, file.path)
        for s, files in enumerate(runner.plans)
        for file in files
    ]
    plan_files = [file for files in runner.plans for file in files]
    single_cpu_action(
        ctx,
        runner = ctx.attr._figure_requests[DefaultInfo].files_to_run,
        args = [
            "--plan=" + simulations.manifest.path,
            "--block=" + runner.block_under_test.path,
            "--extracted=" + runner.extracted.path,
        ] + [
            "--first=%s=%s" % (name, file.path)
            for name, file in runner.first.items()
        ] + [
            "--first-inputs=%s=%s" % (name, file.path)
            for name, file in runner.first_inputs.items()
        ] + plan_args + [
            "--results=" + found.path
            for found in simulations.results
        ] + [
            "--mismatch-results=" + found.path
            for found in simulations.mismatch_results
        ] + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in data.types
        ] + ["--requests=%s=%s" % (name, file.path) for name, file in requests.items()],
        inputs = [simulations.manifest, runner.block_under_test, runner.extracted] +
                 runner.first.values() + runner.first_inputs.values() + plan_files +
                 simulations.results + simulations.mismatch_results +
                 [found.description for found in data.types],
        outputs = requests.values(),
        mnemonic = "LedareFigureRequests",
        progress_message = "Writing the show calls of %{label}",
    )
    answered = []
    for found in data.types:
        responses = ctx.actions.declare_file(prefix + found.name + "_responses.binpb")
        single_cpu_action(
            ctx,
            runner = ctx.attr._answer[DefaultInfo].files_to_run,
            args = [
                found.program.executable.path,
                "--requests=" + requests[found.name].path,
                "--responses=" + responses.path,
            ],
            inputs = [requests[found.name]],
            outputs = [responses],
            tools = [found.program],
            mnemonic = "LedareMeasurementShow",
            progress_message = "Showing %s for %%{label}" % found.name,
        )
        answered.append(responses)
    return answered

# A block's bench and spec as a page (`name_<pdk>_bench_view`, manual;
# ledare/view/spec): `<name>_<pdk>_bench_view.html`, and in its output groups
# the view alone (`fragment`, `<name>_<pdk>_bench_view_fragment.html`), its
# plain-text summary (`summary`), and its content in binary (`data`). Of
# what a spec check reads, its bench, spec, descriptors and types'
# descriptions, beside the block's circuit from its schematic, its parameters
# in binary and its requirements, compiled to binary as `binary_proto`
# compiles a textproto, the PDK's descriptor and the fixtures' checked pictures: no
# layout, no simulation and no check (decisions/specs.md, "A
# block's bench and spec are shown by `<block>_<pdk>_bench_view`, ...").
_VIEW_ATTRS = {
    "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
    "circuit": attr.label(mandatory = True, providers = [_SchematicCircuitInfo]),
    "data": attr.output(mandatory = True),
    "html": attr.output(mandatory = True),
    "parameters_binary": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    "pdk": attr.string(mandatory = True),
    "pdk_descriptor": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    # The block's compiled requirements on the process, `name_<pdk>_requirements_binary`.
    "requirements_binary": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    "scenes": attr.label(mandatory = True, providers = [_BenchScenesInfo]),
    # What the target's name ends with after the process, which the view's
    # block is named without.
    "suffix": attr.string(mandatory = True),
    "summary": attr.output(mandatory = True),
    "_bench_view": attr.label(
        default = "//ledare/view/spec:bench_view",
        executable = True,
        cfg = "exec",
    ),
}

_bench_view = rule(
    implementation = _bench_view_impl,
    attrs = _VIEW_ATTRS,
)

# A block's spec check's results as a page (`name_<pdk>_spec_view`, the
# check after layout beside the one before it, and
# `name_<pdk>_prelayout_spec_view`, the check before layout alone; of a block
# without a layout `name_<pdk>_spec_view` is an alias of its
# `name_<pdk>_prelayout_spec_view`, the same page built once, so that every
# block with a spec has both names; manual and testonly, as the checks'
# reports are): the bench view's content
# with each check's results, of its reports (`name_<pdk>_report`,
# `name_<pdk>_postlayout_report`) and its pool's extractions
# (`RunnerPoolInfo`), and nothing else of the check. By default the page
# omits saved vectors for calls whose type draws a figure and trims curves past
# the per-check budget; its `saved_curves` output group (`<name>_saved_curves.html`)
# keeps both figures and saved vectors, and its `all_curves` output group
# (`<name>_all_curves.html`) lifts the per-check budget so every condition keeps
# its curves, figures and operating points.
_spec_view = rule(
    implementation = _bench_view_impl,
    attrs = _VIEW_ATTRS | {
        # The layout's view of a block with a layout, its
        # `name_<pdk>_gds_view`, whose fragment the page holds.
        "layout_view": attr.label(),
        "postlayout_report": attr.label(),
        "postlayout_simulations": attr.label(providers = [RunnerPoolInfo, SimulationsInfo]),
        "schematic_report": attr.label(mandatory = True),
        "schematic_simulations": attr.label(mandatory = True, providers = [RunnerPoolInfo, SimulationsInfo]),
        # The answering tool, which runs a type's program on a file of its
        # calls, and the writer of a check's show calls.
        "_answer": attr.label(
            default = "//ledare/spec/runner:answer",
            executable = True,
            cfg = "exec",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_figure_requests": attr.label(
            default = "//ledare/view/spec:figure_requests",
            executable = True,
            cfg = "exec",
        ),
        # The proto of a spec check's report, whose descriptors its
        # reports compile by.
        "_spec_report_proto": attr.label(
            default = "//ledare/spec:spec_report_proto",
            providers = [ProtoInfo],
        ),
    },
)

def _view_attributes(name, block, pdk, kind):
    """The attributes of a spec view of `name` on `pdk` beside its checks'.

    Args:
      name: The block's or variant's name.
      block: Its `name` (`name_library`).
      pdk: The process.
      kind: "prelayout_spec_view" or "spec_view", what the target's and its
        files' names end with.

    Returns:
      A dict of the rule's attributes, its tags and visibility too.
    """
    prefix = name + "_" + pdk
    return dict(
        block = block,
        circuit = ":" + prefix + "_schematic_circuit",
        data = prefix + "_" + kind + ".binpb",
        html = prefix + "_" + kind + ".html",
        parameters_binary = ":" + prefix + "_parameters_binary",
        pdk = pdk,
        pdk_descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
        requirements_binary = ":" + prefix + "_requirements_binary",
        scenes = ":" + prefix + "_bench_scenes",
        summary = prefix + "_" + kind + "_summary.txt",
        tags = ["manual"],
        testonly = True,
    )

def _bench_scenes_test_impl(ctx):
    dirs = [target[_BenchScenesInfo].scenes_dir for target in ctx.attr.scenes]
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(
        output = script,
        content = "#!/bin/sh\nexit 0\n",
        is_executable = True,
    )
    return [
        DefaultInfo(
            executable = script,
            runfiles = ctx.runfiles(files = dirs),
        ),
    ]

# Lightweight test target (`name_bench_scenes_test`) that depends on every
# `<name>_<pdk>_bench_scenes` target so `bazel test //...` and
# `--build_tests_only` always validate every geometry fixture's picture.
_bench_scenes_test = rule(
    implementation = _bench_scenes_test_impl,
    test = True,
    attrs = {
        "scenes": attr.label_list(mandatory = True, providers = [_BenchScenesInfo]),
    },
)

_ProtoSetsInfo = provider(
    doc = "The descriptor sets of the proto_libraries that a library depends on, at any depth.",
    fields = {"sets": "A depset of the Files of their descriptor sets."},
)

def _proto_sets_impl(target, ctx):
    direct = [target[ProtoInfo].transitive_descriptor_sets] if ProtoInfo in target else []
    deps = getattr(ctx.rule.attr, "deps", [])
    found = [dep[_ProtoSetsInfo].sets for dep in deps if _ProtoSetsInfo in dep] if type(deps) == "list" else []
    return [_ProtoSetsInfo(sets = depset(transitive = direct + found))]

# Gathers the descriptor sets of the proto_libraries that a library depends
# on, through each py_proto_library to its proto_library.
_proto_sets = aspect(
    implementation = _proto_sets_impl,
    attr_aspects = ["deps"],
)

def _parameters_descriptors_impl(ctx):
    sets = depset(transitive = [dep[_ProtoSetsInfo].sets for dep in ctx.attr.deps])
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    args = ctx.actions.args()
    args.add(out)
    args.add_all(sets)

    # A FileDescriptorSet's files are a repeated field, so the sets' bytes
    # written one after another are the set of all their files, each once,
    # as each proto_library's own set holds its own files.
    ctx.actions.run_shell(
        command = 'out="$1"; shift; cat "$@" > "$out"',
        arguments = [args],
        inputs = sets,
        outputs = [out],
        mnemonic = "LedareParametersDescriptors",
        progress_message = "Writing the descriptor set of the protos of %{label}",
    )
    return [DefaultInfo(files = depset([out]), data_runfiles = ctx.runfiles(files = [out]))]

# The descriptor set of every proto that a block's code depends on,
# `name_parameters_descriptors.binpb`, its parameters message's among them,
# as the build compiled them: what a stick diagram's formulas are typed by
# (stick_format.md, "Typing from the parameters' descriptor"), and a
# schematic file's parameters are read and typed by, and the framework's
# actions decode the parameters by, so that no block code runs to read them.
_parameters_descriptors = rule(
    implementation = _parameters_descriptors_impl,
    attrs = {
        # The block's code, `name_code`; for a block whose schematic is a
        # file, its `deps` and children, as its `name_code` holds the
        # generated module, which is written from this set.
        "deps": attr.label_list(mandatory = True, aspects = [_proto_sets]),
    },
)

def _forwarded(library, validation = None):
    """The providers of a py_library, forwarded unchanged.

    What depends on the target that returns them imports the library as it
    would the library itself: rules_python reads PyInfo, the default
    runfiles and, for C extensions, PyCcLinkParamsInfo of a dependency;
    coverage reads InstrumentedFilesInfo; and the aspects' output groups,
    such as ty's, are forwarded. No default files. If `validation` is given,
    it is merged into `OutputGroupInfo._validation`.
    """
    providers = [
        DefaultInfo(
            files = depset(),
            default_runfiles = library[DefaultInfo].default_runfiles,
            data_runfiles = library[DefaultInfo].data_runfiles,
        ),
        library[PyInfo],
    ]
    for forwarded in (PyCcLinkParamsInfo, InstrumentedFilesInfo):
        if forwarded in library:
            providers.append(library[forwarded])
    if OutputGroupInfo in library or validation:
        groups = {}
        if OutputGroupInfo in library:
            existing = library[OutputGroupInfo]
            for group in dir(existing):
                value = getattr(existing, group)
                if type(value) == "depset":
                    groups[group] = value
        if validation:
            prev = [groups["_validation"]] if "_validation" in groups else []
            groups["_validation"] = depset(transitive = prev + [validation])
        providers.append(OutputGroupInfo(**groups))
    return providers

# The packages of Ledare's own fixtures, which alone may edit what their
# layouts drew (`ledare_layout_edit`).
LEDARE_FIXTURES = "//ledare/tests/"

LedareLayoutEditInfo = provider(
    doc = "A fixture's own program that edits what its layout drew (`ledare_layout_edit`).",
    fields = {
        "program": "The program's FilesToRunProvider, in the exec configuration.",
    },
)

def _layout_edit_impl(ctx):
    if not ctx.attr.testonly:
        fail("%s: a layout's edit is for Ledare's fixtures alone, which are `testonly`, and so is it: make it with `ledare_layout_edit`" % ctx.label)
    if ctx.label.repo_name or not ("//%s/" % ctx.label.package).startswith(LEDARE_FIXTURES):
        fail("%s: a layout's edit is for Ledare's fixtures alone, under %s" % (ctx.label, LEDARE_FIXTURES))
    return [LedareLayoutEditInfo(program = ctx.attr.program[DefaultInfo].files_to_run)]

# A fixture's own program that edits what its layout drew, which
# `ledare_block`'s `layout_edit` names (`ledare_layout_edit`).
_layout_edit = rule(
    implementation = _layout_edit_impl,
    attrs = {
        "program": attr.label(mandatory = True, executable = True, cfg = "exec"),
    },
)

def ledare_layout_edit(name, srcs, deps = [], main = None, visibility = None):
    """A program of one of Ledare's fixtures that edits what its layout drew.

    It adds the shapes that break a rule on purpose and that no diagram
    draws, which `ledare_block`'s `layout_edit` names (decisions/blocks.md,
    "One of Ledare's fixtures, under //ledare/tests, may edit what its stick
    diagram drew, ..."): a
    `testonly` Python program, `name_program`, and `name`, which
    `layout_edit` takes, `testonly` too, so that a block that isn't can't
    depend on it, in a package of Ledare's fixtures, under //ledare/tests,
    alone.

    Args:
      name: The edit, which `layout_edit` names.
      srcs: The program's Python, its main module first unless `main`.
      deps: What it imports.
      main: Its main module, else the first of `srcs`.
      visibility: The edit's visibility.
    """
    py_binary(
        python_version = PYTHON_VERSION,
        name = name + "_program",
        testonly = True,
        srcs = srcs,
        main = main or srcs[0],
        deps = deps,
        visibility = ["//visibility:private"],
    )
    _layout_edit(
        name = name,
        testonly = True,
        program = ":" + name + "_program",
        visibility = visibility,
    )

def _block_impl(ctx):
    if len(ctx.attr.deps) != 1:
        fail("%s forwards one library, not %d" % (ctx.label, len(ctx.attr.deps)))
    code = ctx.attr.deps[0]
    exceptions_info = ctx.attr.exceptions[_ExceptionsInfo] if ctx.attr.exceptions else None

    # A variant's `deps` is its block's target, which it forwards as a
    # block forwards its code, and whose LedareBlockInfo gives what the
    # variant shares with the block: its code's entry points and binaries,
    # and its children. Its built files and loading-time facts are its own.
    base = code[LedareBlockInfo] if LedareBlockInfo in code else None

    # The block's code, forwarded unchanged (`_forwarded`), with this
    # target's exceptions validation merged into `_validation` so building
    # the block or any dependent validates its exceptions file without making
    # exception outputs inputs to layout or measurement actions. A rule that
    # reads LedareBlockInfo reads these from the same target. No default
    # files: `$(locations ...)` of a block names none of its sources, which
    # are private to its package.
    providers = _forwarded(code, validation = exceptions_info.validation if exceptions_info else None)

    # A block's layout is one of a stick diagram and a procedural layout,
    # either of which places children in rows of cells (decisions/blocks.md,
    # "A block's layout is its stick diagram or its procedural layout, one of
    # them: ...").
    if ctx.file.diagram and ctx.file.layout_script:
        fail("%s: its layout is both a stick diagram, `%s`, and a procedural layout, `%s`, but a block's layout is one of them" % (
            ctx.attr.block,
            ctx.file.diagram.basename,
            ctx.file.layout_script.basename,
        ))
    if ctx.file.diagram and not ctx.file.diagram_descriptors:
        fail("%s: a block with a stick diagram needs the descriptor set of its code's protos, `diagram_descriptors`" % ctx.label)

    # A program that edits what a layout drew is a fixture's of Ledare's
    # alone, under //ledare/tests, made `testonly` by `ledare_layout_edit`,
    # whose provider the attribute asks for, so that a block that isn't
    # `testonly` can't depend on one (decisions/blocks.md, "One of Ledare's
    # fixtures, under //ledare/tests, may edit what its stick diagram drew,
    # ..."): the target's own or, a variant's, its block's, which it takes
    # with the layout, each held to the target's own package, so that a
    # variant elsewhere of a fixture with an edit is refused too.
    if (ctx.attr.layout_edit or (base and base.layout_edit)) and not ctx.attr.block.startswith(LEDARE_FIXTURES):
        fail("%s: its layout is edited after its drawing by %s (`layout_edit`), which is for Ledare's fixtures alone, under %s: a block draws its layout from its diagram or its script, and nothing edits it after" % (
            ctx.attr.block,
            "`%s`" % ctx.attr.layout_edit.label if ctx.attr.layout_edit else "its block's fixture's own program, %s's" % base.block,
            LEDARE_FIXTURES,
        ))

    if ctx.file.layout_script and not ctx.file.diagram_descriptors:
        fail("%s: a block with a procedural layout needs the descriptor set of its code's protos, `diagram_descriptors`" % ctx.label)

    # The levels of the diagram's or the script's subcells, whose chains its
    # layout targets declare at analysis (layout.bzl, `_stick_actions`,
    # `_script_actions`): a level more draws nothing where no subcell is
    # that deep, and the front end or the host's plan refuses a call deeper
    # than the levels given, naming the depth that it needs (stick_format.md
    # and procedural_layouts.md, "Subcells"). A variant's are its block's.
    if ctx.attr.subcell_depth < 1:
        fail("%s: subcell_depth = %d, but a %s's subcells have one level at least, 1 where a subcell calls none" % (
            ctx.attr.block,
            ctx.attr.subcell_depth,
            "procedural layout" if ctx.file.layout_script else "stick diagram",
        ))

    if base:
        shared = base
        view_children = code[_BlockViewChildrenInfo].children if _BlockViewChildrenInfo in code else {}
    else:
        for attribute in ("parameters_type", "script", "script_descriptors", "stages"):
            if not getattr(ctx.attr, attribute):
                fail("%s: a block's `name` states its %s, which only a variant's takes from its block" % (ctx.label, attribute))

        # Its generator file, which the framework's programs, the drawers
        # and its description read, as a block that isn't finished has one
        # too: written here, which has the schematic file, the descriptor
        # set and the children already (docs/proposals/
        # symbolic_block_macros.md, "The block's description").
        generator = ctx.actions.declare_file(ctx.label.name + "_generator.binpb")
        generator_file_action(
            ctx,
            out = generator,
            script = ctx.file.script,
            descriptors = ctx.file.script_descriptors,
            parameters_type = ctx.attr.parameters_type,
            children = {field: target[LedareBlockInfo].generator for field, target in ctx.attr.children.items()},
            front_end = ctx.executable._schi_declarations if schematic_kind(ctx.file.script.basename) == ".schi" else ctx.executable._script_declarations,
            finish = ctx.executable._finish,
            writer = ctx.executable._generator_writer,
        )

        diagram = struct(
            file = ctx.file.diagram,
            descriptors = ctx.file.diagram_descriptors,
            pdks = tuple(ctx.attr.processes),
            block = ctx.attr.block,
            subcell_depth = ctx.attr.subcell_depth,
            declarations = ctx.executable._stick_declarations,
            expand = ctx.executable._stick_expand,
            pdk_descriptors = ctx.file._pdk_descriptors,
            draw = ctx.executable._draw,
            draw_runfiles = ctx.attr._draw[DefaultInfo].default_runfiles,
        ) if ctx.file.diagram else None
        layout_script = struct(
            file = ctx.file.layout_script,
            descriptors = ctx.file.diagram_descriptors,
            pdks = tuple(ctx.attr.processes),
            block = ctx.attr.block,
            subcell_depth = ctx.attr.subcell_depth,
            host = ctx.executable._script_layout,
            draw = ctx.executable._draw,
            draw_runfiles = ctx.attr._draw[DefaultInfo].default_runfiles,
        ) if ctx.file.layout_script else None
        script = struct(
            file = ctx.file.script,
            descriptors = ctx.file.script_descriptors,
            parameters_type = ctx.attr.parameters_type,
        )
        data = ctx.attr.spec_data[LedareSpecDataInfo] if ctx.attr.spec_data else None
        if bool(data) != bool(ctx.file.spec_hooks):
            fail("%s: a spec of data's block states its file, `spec_data`, and its hooks', `spec_hooks`, together" % ctx.label)
        views_by_block = {found.block: found for found in [target[_BlockSchematicViewsInfo] for target in ctx.attr.children_views]}
        view_children = {
            field: views_by_block[target[LedareBlockInfo].block]
            for field, target in ctx.attr.children.items()
            if target[LedareBlockInfo].block in views_by_block
        }
        shared = struct(
            children = _children_of(ctx.attr.children, ctx.attr.children_cells, ctx.attr.children_circuits),
            diagram = diagram,
            generator = generator,
            layout = (diagram or layout_script).file.short_path if diagram or layout_script else None,
            layout_edit = ctx.attr.layout_edit[LedareLayoutEditInfo].program if ctx.attr.layout_edit else None,
            layout_script = layout_script,
            process = ctx.attr.process or None,
            script = script,
            # A spec of data's class is named by its hooks' file, as a
            # program imports it (ledare/spec/data_spec.py) from its
            # runfiles.
            spec = _DATA_SPEC_MODULE + ":" + _rlocationpath(ctx, ctx.file.spec_hooks) if data else None,
            spec_data = data,
            spec_file = ctx.file.spec_hooks,
            spec_libraries = ctx.attr.spec_libraries,
            process_library = ctx.attr.process_library,
        )

    # A variant takes its block's schedule unless it states its own.
    simulations = base.simulations if base and not ctx.attr.stages else simulation_schedule(
        stages = ctx.attr.stages,
    )
    symmetry_simulations = simulation_schedule(stages = _SYMMETRY_STAGES)

    # Nothing here reaches the runfiles of what depends on the block: a
    # check that needs a file gets it from this provider, as the matching
    # test gets the parameter files of the blocks that it knows as drawn by
    # their own tests (_matching_arguments).
    providers.append(LedareBlockInfo(
        block = ctx.attr.block,
        children = shared.children,
        diagram = shared.diagram,
        electromigration_opt_out = exceptions_info.electromigration_opt_out if exceptions_info else None,
        exceptions = exceptions_info.checks if exceptions_info else {},
        guideline_files = exceptions_info.guidelines if exceptions_info else {},
        owner = base.owner if base else ctx.attr.block,
        generator = shared.generator,
        layout = shared.layout,
        layout_edit = shared.layout_edit,
        layout_script = shared.layout_script,
        parameters_files = {pdk: _single_file(target) for pdk, target in ctx.attr.parameters_files.items()},
        process = shared.process,
        processes = ctx.attr.processes,
        requirements_files = {pdk: _single_file(target) for pdk, target in ctx.attr.requirements_files.items()},
        script = shared.script,
        simulations = simulations,
        spec = shared.spec,
        spec_data = shared.spec_data,
        spec_file = shared.spec_file,
        spec_libraries = shared.spec_libraries,
        process_library = shared.process_library,
        symmetry_simulations = symmetry_simulations,
        unsimulated = dict(ctx.attr.unsimulated),
        declined_estimates = dict(ctx.attr.declined_estimates),
        estimate_overrides = {pdk: json.decode(overrides) for pdk, overrides in ctx.attr.estimate_overrides.items()},
        transient_figures_files = exceptions_info.transient_figures if exceptions_info else {},
    ))
    providers.append(_BlockViewChildrenInfo(children = view_children))
    params_view_variant_of = code[_BlockParametersViewInfo] if base and _BlockParametersViewInfo in code else None
    params_view_children = params_view_variant_of.children if params_view_variant_of else {
        field: target[_BlockParametersViewInfo]
        for field, target in ctx.attr.children.items()
        if _BlockParametersViewInfo in target
    }
    providers.append(_BlockParametersViewInfo(
        id = str(ctx.label),
        block = ctx.attr.block,
        name = ctx.attr.block.rpartition(":")[2] or ctx.attr.block,
        variant_of = params_view_variant_of,
        children = params_view_children,
        parameters_type = shared.script.parameters_type,
        requirements_type = params_view_variant_of.requirements_type if params_view_variant_of else (shared.spec_data.requirements_type if shared.spec_data else ""),
        raw_parameters_values = dict(ctx.attr.raw_parameters_values),
        raw_requirements_values = dict(ctx.attr.raw_requirements_values),
    ))
    return providers

# A block's `name` (or `name_library`, for an unfinished block or one
# without a spec): its
# code, which it forwards, and LedareBlockInfo, which `ledare_block` fills
# in; or a variant's, which forwards its block's target and takes what it
# shares with the block from the block's LedareBlockInfo
# (`ledare_variant`). See LedareBlockInfo in block_info.bzl for each value.
_block = rule(
    implementation = _block_impl,
    attrs = dict(GENERATOR_FILE_ATTRS, **{
        "block": attr.string(mandatory = True),
        # Dict from a field of the block's parameters to its child's
        # target, a block's `name`, for a parent. Not a variant's: its
        # block's are its own.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The children's `name_cells`, for a parent with a layout, which
        # places the cells that they gather (_BlockCellsInfo); not a
        # variant's, as `children`.
        "children_cells": attr.label_list(providers = [_BlockCellsInfo]),
        # The children's `name_schematic_circuits`, for a parent whose
        # schematic is a file, which reads the circuits that they gather
        # (_BlockCircuitsInfo); not a variant's, as `children`.
        "children_circuits": attr.label_list(providers = [_BlockCircuitsInfo]),
        # The children's `name_schematic_views`, for a parent whose schematic
        # is a drawn `.schi` file, carried on `_BlockViewChildrenInfo` so only
        # `_schematic_view` and `_block_schematic_views` read them; not a
        # variant's, as `children`.
        "children_views": attr.label_list(providers = [_BlockSchematicViewsInfo]),
        # Dict from an estimate of Ledare's that the block declines to why
        # (`declined_estimates`; a block's or a variant's own, never its
        # block's).
        "declined_estimates": attr.string_dict(),
        # The block's code, `name_code`, or a variant's block's target: a
        # list of one, under the name that the aspects which follow a
        # library's dependencies (ty's, and _depended_on) follow.
        "deps": attr.label_list(mandatory = True, providers = [PyInfo]),
        # The block's stick diagram, `layout` of `ledare_block` where it
        # names a `.stk` file, from which the framework's actions draw its
        # layout, and the descriptor set of the protos of its code, which
        # types the diagram's formulas and reads a procedural layout's
        # parameters (`name_parameters_descriptors`); a variant takes both
        # from its block.
        "diagram": attr.label(allow_single_file = [".stk"]),
        "diagram_descriptors": attr.label(allow_single_file = [".binpb"]),
        # Dict from process to `estimate_overrides` there, as json.encode
        # gives it (a block's or a variant's own, never its block's).
        "estimate_overrides": attr.string_dict(),
        # The target's `name_exceptions_extract` when it names exceptions.
        "exceptions": attr.label(providers = [_ExceptionsInfo]),
        # A fixture's own program that edits what its layout actions drew
        # (`ledare_block`'s `layout_edit`), made by `ledare_layout_edit`,
        # which a variant takes from its block.
        "layout_edit": attr.label(providers = [LedareLayoutEditInfo]),
        # The block's procedural layout, `layout` of `ledare_block` where it
        # names a `.stk.star` file, from which the framework's actions draw its
        # layout, by the descriptor set of `diagram_descriptors`, as a
        # diagram's; a variant takes it from its block.
        "layout_script": attr.label(allow_single_file = [".stk.star"]),
        "parameters_files": attr.string_keyed_label_dict(allow_files = [".binpb"], mandatory = True),
        # For a block whose schematic is a file, `ledare_block`'s
        # `parameters_type`; a variant takes it from its block.
        "parameters_type": attr.string(),
        # The module of the gradients across the die that a spec of data's
        # checks are given (`spec_of_data`'s `process`), which a variant
        # takes from its block.
        "process": attr.string(),
        # Of a spec of data, the libraries that import it as a spec's
        # class (`name_spec_deps`), and of those the gradients' module
        # alone, which its LedareBlockInfo names.
        "process_library": attr.label(providers = [PyInfo]),
        "processes": attr.string_list(mandatory = True),
        # View-only inline BUILD values for `_BlockParametersViewInfo` (strings
        # only, adding no label dependencies to `_block`).
        "raw_parameters_values": attr.string_dict(),
        "raw_requirements_values": attr.string_dict(),
        # Without a spec, none: a block may lack one, and then has no
        # requirements.
        "requirements_files": attr.string_keyed_label_dict(allow_files = [".binpb"]),
        # The block's schematic file, a script or a drawn schematic,
        # `schematic` of `ledare_block`, and the descriptor set of its protos,
        # which its parameters are read by (`name_parameters_descriptors`); a
        # variant takes both from its block.
        "script": attr.label(allow_single_file = list(SCHEMATIC_KINDS)),
        "script_descriptors": attr.label(allow_single_file = [".binpb"]),
        # The spec: a spec of data's file (`name_data_spec`) and its hooks'
        # (`name_hooks_spec`), which a variant takes from its block.
        "spec_data": attr.label(providers = [LedareSpecDataInfo]),
        "spec_hooks": attr.label(allow_single_file = [".binpb"]),
        "spec_libraries": attr.label(providers = [PyInfo]),
        # The schedule, which a variant that states none takes from its
        # block: 0 for none.
        "stages": attr.int(),
        # The levels of the stick diagram's or the procedural layout's
        # subcells, `subcell_depth` of `ledare_block`, which a variant takes
        # from its block, as its layout.
        "subcell_depth": attr.int(default = 1),
        # Dict from a kind of simulation that the spec checks leave out to
        # why (`unsimulated`; a block's or a variant's own, never its
        # block's).
        "unsimulated": attr.string_dict(),
        # The drawing program, which a tool that draws a diagram's or a
        # script's block in its process runs (LedareBlockInfo's `diagram`
        # and `layout_script`), as the build's drawing actions do, in the
        # configuration of the tools whose runfiles carry it, as Stick's
        # programs.
        "_draw": attr.label(default = "//ledare/layout/draw:draw", executable = True, cfg = "target"),
        # Stick's programs and pdk.proto's descriptor set, which a tool that
        # draws a diagram block in its process runs and reads
        # (LedareBlockInfo's `diagram`), in the configuration of the tools
        # whose runfiles carry them.
        "_pdk_descriptors": attr.label(default = "//ledare/layout/stick/frontend:pdk_descriptors", allow_single_file = True),
        # The front ends of the two kinds of schematic file, whose paths in
        # the runfiles a block's generator file holds, its kind's
        # (`SCHEMATIC_KINDS`), as the block's code carries them.
        "_schi_declarations": attr.label(default = SCHEMATIC_KINDS[".schi"].front_end, executable = True, cfg = "target"),
        "_script_declarations": attr.label(default = SCHEMATIC_KINDS[".schi.star"].front_end, executable = True, cfg = "target"),
        # The procedural layouts' host, which a tool that draws a script's
        # block in its process runs (LedareBlockInfo's `layout_script`), as
        # Stick's programs.
        "_script_layout": attr.label(default = "//ledare/layout/procedural:script_layout", executable = True, cfg = "target"),
        "_stick_declarations": attr.label(default = "//ledare/layout/stick:stick_declarations", executable = True, cfg = "target"),
        "_stick_expand": attr.label(default = "//ledare/layout/stick:stick_expand", executable = True, cfg = "target"),
    }),
)

def _schematic_impl(ctx):
    if len(ctx.attr.deps) != 1:
        fail("%s forwards one library, not %d" % (ctx.label, len(ctx.attr.deps)))

    # Its code, forwarded as `name` forwards the block's (`_forwarded`), and
    # the block's LedareBlockInfo, so that the `_depended_on` aspect finds
    # whose code it is in a block that depends on it.
    return _forwarded(
        ctx.attr.deps[0],
        validation = _output_group_validation(ctx.attr.block),
    ) + [ctx.attr.block[LedareBlockInfo]]

# A block's code without its layout's, `name_schematic`
# (`name_library_schematic` for an unfinished block, or one without a
# spec): its `srcs` and their dependencies, with its children's
# `name_schematic`; or a variant's,
# which forwards its block's. The programs that plan and judge a spec
# check, and a layout's symmetry and pool checks, which read what the
# layout's action drew and draw nothing, depend on it rather than on
# `name`, so that the layout's code, the routing and scipy and HiGHS, which
# the routing's lowering solves with, are in none of their sandboxes, and
# an edit of the layout's code reruns none of them
# (decisions/blocks.md, "A block's layout code is apart from its other
# code, ...").
_schematic = rule(
    implementation = _schematic_impl,
    attrs = {
        # The block's or the variant's `name` (`name_library`), whose
        # LedareBlockInfo it returns too.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # `name_schematic_code`, or a variant's block's `name_schematic`: a
        # list of one, under the name that the aspects which follow a
        # library's dependencies follow.
        "deps": attr.label_list(mandatory = True, providers = [PyInfo]),
    },
)

def _schematic_of(label):
    """The label of a block's or variant's `name_schematic`.

    Args:
      label: The block's or variant's `name`, as "//blocks/inverter" or
        ":inverter_x3".

    Returns:
      Its `name_schematic`'s label.
    """
    if ":" not in label:
        label = label + ":" + label.rsplit("/", 1)[-1]
    return label + "_schematic"

def _measurement_types_of(label):
    """The label of a block's or variant's `name_measurement_types`.

    Args:
      label: The block's or variant's `name`, as `_schematic_of` takes it.

    Returns:
      Its `name_measurement_types`'s label.
    """
    if ":" not in label:
        label = label + ":" + label.rsplit("/", 1)[-1]
    return label + "_measurement_types"

def _library_of(measurement):
    """The label of a measurement type's `name_library`, its code.

    Args:
      measurement: A `ledare_measurement`'s `name`, as a label.

    Returns:
      Its `name_library`'s label.
    """
    found = native.package_relative_label(measurement)
    return str(found.same_package_label(found.name + "_library"))

def _block_requirements_impl(ctx):
    pdk = ctx.attr.pdk
    out = ctx.outputs.out or ctx.actions.declare_file(ctx.label.name + ".binpb")
    if ctx.attr.block:
        if ctx.attr.spec_data:
            fail("%s: a variant's requirements take `spec_data` from its block's LedareBlockInfo" % ctx.label)
        info = _variant_block(ctx, pdk)
        data = info.spec_data
        base = info.requirements_files[pdk]
        variant = [
            "--variant-of=" + info.block,
            "--base-binpb=" + base.path,
            "--base-path=" + base.short_path,
        ]
        inputs = [data.descriptors, base]
    else:
        if not ctx.attr.spec_data:
            fail("%s needs `spec_data` (or `block` for a variant)" % ctx.label)
        data = ctx.attr.spec_data[LedareSpecDataInfo]
        variant = []
        inputs = [data.descriptors]

    raw_file, raw_short = _stage1_input(ctx, data.requirements_type, [data.descriptors])
    arguments = [
        "--kind=requirements",
        "--descriptor-set=" + data.descriptors.path,
        "--message=" + data.requirements_type,
        "--source=" + ctx.attr.source,
        "--out-binpb=" + out.path,
    ] + variant
    if raw_file:
        arguments += [
            "--file-binpb=" + raw_file.path,
            "--file-path=" + raw_short,
        ]
        inputs.append(raw_file)
    if ctx.attr.values:
        arguments.append("--values=" + ctx.attr.values)
    ctx.actions.run(
        executable = ctx.executable._merge_parameters,
        arguments = arguments,
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareRequirements",
        progress_message = "Checking the requirements of %{label}",
    )
    return [
        DefaultInfo(files = depset([out]), data_runfiles = ctx.runfiles(files = [out])),
        _BuiltProtoInfo(raw_file = raw_file, raw_short_path = raw_short),
    ]

# A block's or variant's requirements on a process, `<name>.binpb`:
# deterministic binary proto built and checked by
# `//ledare/params:merge_parameters --kind=requirements` from its optional
# Stage-1 compiled raw file (`file_binary` or `file`), optional inline
# `values`, and (for a variant) its block's built requirements (`block`). In
# the runfiles of what has it in its `data`, as a genrule's outputs are.
_block_requirements = rule(
    implementation = _block_requirements_impl,
    attrs = {
        # For a variant: its block's target (`name`).
        "block": attr.label(providers = [LedareBlockInfo]),
        # Raw requirement file (`.txtpb` or `.binpb`), for standalone tests.
        "file": attr.label(allow_single_file = [".txtpb", ".binpb"]),
        # Stage-1 compiled raw requirement file (`name_<pdk>_requirements_file_binary`).
        "file_binary": attr.label(providers = [_BlockProtoBinaryInfo]),
        # Whether the variant states that it has no layout
        # (`has_layout = False`), which must be whether its block has none.
        "layoutless": attr.bool(),
        # Optional explicit output label (`<name>.binpb`).
        "out": attr.output(),
        "pdk": attr.string(mandatory = True),
        # What errors name: the block/variant and the process.
        "source": attr.string(mandatory = True),
        # For a base block: its `name_data_spec` target.
        "spec_data": attr.label(providers = [LedareSpecDataInfo]),
        # Inline values on the process, as json.encode gives them, or "" for none.
        "values": attr.string(),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_merge_parameters": _MERGE_PARAMETERS,
    },
)

def _parameters_text(source, library, generator, spec, parameters, requirements):
    """The module of a parameters library, `library`, of `source`.

    It makes a `Library` of the generator and the spec, or a `Parameters` of
    the generator alone, without `spec`, from the files' paths in the
    runfiles, and names its members (ledare/parameters_library.py). The
    spec's class, a spec of data's, is its module's attribute of its hooks'
    file's path, as a program imports it (ledare/spec/data_spec.py), which
    ty types as a spec of any requirements.
    """
    generator_module, _, generator_function = generator.partition(":")
    _, _, spec_class = spec.partition(":")
    imports = ["from %s import %s as _generator" % (generator_module, generator_function)]
    made = []
    arguments = ["_generator"]
    if spec:
        imports.append("from ledare.spec import data_spec as _data_spec")
        made = ["_Spec = getattr(_data_spec, %s)" % json.encode(spec_class), ""]
        arguments.append("_Spec")
    arguments.append(json.encode(source))
    names = ["PROCESSES = _LIBRARY.processes", "parameters = _LIBRARY.parameters", "parameters_file = _LIBRARY.parameters_file"]
    files = [("parameters", parameters)]
    if spec:
        files.append(("requirements", requirements))
        names += ["requirements = _LIBRARY.requirements", "requirements_file = _LIBRARY.requirements_file"]
    for kind, rlocations in files:
        arguments.append("%s={\n%s    }" % (kind, "".join([
            "        %s: %s,\n" % (json.encode(pdk), json.encode(rlocation))
            for pdk, rlocation in rlocations.items()
        ])))
    return "\n".join([
        '"""The built %s of a block, on each of its processes.' % ("parameters and requirements" if spec else "parameters"),
        "",
        "Of " + source + ", as its targets use them. ledare/ledare.bzl",
        "writes this module for its parameters library,",
        library + ", whose runfiles have the files",
        "(see ledare/parameters_library.py).",
        '"""',
        "",
    ] + imports + [
        "from ledare import parameters_library",
        "",
    ] + made + [
        "_LIBRARY = parameters_library.%s(" % ("Library" if spec else "Parameters"),
    ] + ["    %s," % argument for argument in arguments] + [
        ")",
        "",
    ] + names) + "\n"

def _parameters_module_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    parameters = info.parameters_files
    requirements = info.requirements_files
    spec = info.spec or ""
    out = ctx.actions.declare_file(ctx.attr.module + ".py")
    ctx.actions.write(out, _parameters_text(
        ctx.attr.source,
        "//%s:%s" % (ctx.label.package, ctx.attr.module),
        legacy_generator(info),
        spec,
        {pdk: _rlocationpath(ctx, file) for pdk, file in parameters.items()},
        {pdk: _rlocationpath(ctx, file) for pdk, file in requirements.items()},
    ))

    # A spec of data's class is its hooks' file, which the module imports
    # from the runfiles, as the block's code doesn't carry it.
    spec_files = [info.spec_file] if info.spec_file else []
    return [
        DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = list(parameters.values()) + list(requirements.values()) + spec_files),
        ),
    ]

# The module of a parameters library, `<module>.py`, written from the
# LedareBlockInfo of a block or a variant: it imports the block's generator
# and spec, by which ty types what it reads, the block's built parameters
# and requirements on each process (ledare/parameters_library.py). With
# the files in its runfiles, for the library's `data`.
_parameters_module = rule(
    implementation = _parameters_module_impl,
    attrs = {
        # The block's `name` (`name_library` for one that isn't finished),
        # or a variant's.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The module's name, the library's.
        "module": attr.string(mandatory = True),
        # What the module's docstring and errors name the files of.
        "source": attr.string(mandatory = True),
    },
)

def _block_description_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    stem = ctx.label.name.removesuffix("_file")
    rlocation = lambda file: _rlocationpath(ctx, file)
    text = ctx.actions.declare_file(stem + ".txtpb")
    out = ctx.actions.declare_file(stem + ".binpb")
    ctx.actions.write(text, "\n".join([
        "# proto-file: ledare/block.proto",
        "# proto-message: ledare.BlockDescription",
        "",
        proto.encode_text(struct(
            block = info.block,
            generator = rlocation(info.generator),
            parameters_message = info.script.parameters_type,
            requirements_message = info.spec_data.requirements_type if info.spec_data else "",
            processes = [
                struct(
                    name = pdk,
                    parameters = rlocation(info.parameters_files[pdk]),
                    requirements = rlocation(info.requirements_files[pdk]) if pdk in info.requirements_files else "",
                )
                for pdk in info.processes
            ],
        )),
    ]))
    binary_proto_action(
        ctx,
        src = text,
        out = out,
        message = "ledare.BlockDescription",
        descriptor_sets = ctx.attr._block_proto[ProtoInfo].transitive_descriptor_sets,
    )
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, info.generator] + info.parameters_files.values() + info.requirements_files.values()),
    )]

# A block's or a variant's description, `<name>_description.binpb`, for
# tests and tools, which ledare/block.py reads (`load`): from the
# LedareBlockInfo of the target that its checks read, `name`, or
# `name_library` for a block that isn't finished, its label, its generator
# file's path, its messages' names, and its built parameters and
# requirements on each process, by their paths in the runfiles, which it
# carries in its runfiles. Named `<name>_description_file`, whose
# `_file` its files' names drop, for `<name>_description`, the library
# that a test depends on (`_block_checks`).
_block_description = rule(
    implementation = _block_description_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_block_proto": attr.label(default = "//ledare:block_proto", providers = [ProtoInfo]),
    },
)

def _block_libraries_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    if ctx.attr.which == "children":
        # What makes a class of a child's spec of data, which the children
        # test imports by the child's reference to read its use, the same
        # for every such child; its gradients' module it doesn't import.
        data = [child for child in info.children.values() if child.info.spec_libraries]
        library = ctx.attr._data_spec if data else None
    elif ctx.attr.which == "spec":
        library = info.spec_libraries
    else:
        library = info.process_library
    if library:
        return _forwarded(library)
    return [DefaultInfo(files = depset()), PyInfo(transitive_sources = depset())]

# The libraries that a block's LedareBlockInfo names for the programs that
# read its spec of data, forwarded (`_forwarded`): with `which` "spec", what
# imports it as a spec's class and the gradients' module
# (`spec_libraries`), which the checks that read its hooks, the children
# test, the sweep and the parameters library import; with "process", the
# gradients' module alone (`process_library`), which a spec check's `dut`
# program imports; with "children", what makes a class of a direct child's
# spec of data, where one of its children has one, which its children test
# imports to read the child's use, whatever the block's own spec is. Of a
# block or a variant whose spec is Python's, none: its class is the block's
# code, as a Python child's is its code, which the parent's carries. So the
# block's code carries neither, and an edit of the format's crate, which the
# class's extension links, reruns no program that doesn't read the spec, as its
# layout's generator
# (decisions/specs.md, "A spec of data reaches only the actions that read
# it, ..."). A rule, as a variant's macro can't know its block's spec when
# BUILD files load.
_block_libraries = rule(
    implementation = _block_libraries_impl,
    attrs = {
        # The block's `name` (`name_library` for an unfinished block), or a
        # variant's.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "which": attr.string(mandatory = True, values = ["children", "process", "spec"]),
        "_data_spec": attr.label(default = "//ledare/spec:data_spec", providers = [PyInfo]),
    },
)

def _parameters_library(name, block, source, visibility, spec_libraries = []):
    """A parameters library, `name`, of `block`'s parameters.

    It is testonly, as no block's code may read files: block code can't
    depend on it (and the purity test refuses its import).

    Args:
      name: The library, `<block>_parameters` for a block's or a variant's.
      block: The block's `name`, or `name_library`, whose code the library
        depends on, so that its module imports the generator and the spec.
      source: What its module names the files of: the block's label.
      visibility: The library's: the block's, so that a block that isn't
        finished keeps its library to those that may use its
        `name_library` (`_UNFINISHED_USERS`).
      spec_libraries: The block's `_block_libraries` of its spec, which its
        module imports as the block's spec, where it has one.
    """
    _parameters_module(
        name = name + "_module",
        testonly = True,
        block = block,
        module = name,
        source = source,
        visibility = ["//visibility:private"],
    )
    py_library(
        name = name,
        testonly = True,
        srcs = [":" + name + "_module"],
        data = [":" + name + "_module"],
        deps = [
            block,
            Label("//ledare:parameters_library"),
        ] + spec_libraries,
        visibility = visibility,
    )

_DependedOnInfo = provider(
    doc = "The blocks that a target depends on, by their LedareBlockInfo.",
    fields = {
        "codes": "Depset of (label, owner, generator file, modules) tuples.",
    },
)

def _modules(target):
    """The dotted modules of `target`'s own Python sources, its PyInfo's.

    Sorted, as ledare/child.py reads them as a set: so the `--other`
    arguments that list them don't change with the order of a block's
    `srcs`, nor with where the module that the build writes of its
    schematic's file comes among them.
    """
    return tuple(sorted([
        file.short_path.removesuffix(".py").replace("/", ".")
        for file in target[PyInfo].direct_original_sources.to_list()
        if file.extension == "py" and not file.short_path.startswith("../")
    ]))

def _depended_on_impl(target, ctx):
    # Whose code a block is, its generator file and the modules of its
    # sources: for the children tests of the blocks that depend on it,
    # which fail for another block's module at parameters that no child has
    # (ledare/children.py), and their matching tests, which fail for a cell
    # of another block's code that no block's own test checks.
    codes = []
    if LedareBlockInfo in target:
        info = target[LedareBlockInfo]

        # A block's code without its layout's (`_schematic`) names the
        # block's modules as its `name` does, so that a block that depends on
        # both counts the other once.
        code = ctx.rule.attr.block if ctx.rule.kind == "_schematic" else target
        codes = [(info.block, info.owner, info.generator, _modules(code))]
    transitive_codes = []
    for attribute in ("deps", "data"):
        value = getattr(ctx.rule.attr, attribute, [])
        if type(value) == "list":
            transitive_codes += [dep[_DependedOnInfo].codes for dep in value if _DependedOnInfo in dep]

    # A block's own after those of the blocks that its code depends on.
    return [_DependedOnInfo(
        codes = depset(transitive = transitive_codes + [depset(codes)]),
    )]

# Gathers the LedareBlockInfo of every block in a library's dependencies.
_depended_on = aspect(
    implementation = _depended_on_impl,
    attr_aspects = ["deps", "data"],
)

def _other_arguments(target, path):
    """The `--other` arguments of the children and matching tests and the sweep.

    Whose code each other block that the block `target` depends on is: its
    label, its generator file and the modules of its sources, as the
    `_depended_on` aspect gathers them (see ledare/child.py). The block's
    own code isn't another's, nor is that of any target whose code is the
    same block's, its owner's, as a variant's block's is the variant's.

    Args:
      target: The block's target, with the `_depended_on` aspect.
      path: The function that gives a File's path as the tool finds it.

    Returns:
      A struct of `args` and `files`, the generator files that they name,
      which the tool's inputs or runfiles carry.
    """
    owner = target[LedareBlockInfo].owner
    others = [
        (block, generator, modules)
        for block, block_owner, generator, modules in target[_DependedOnInfo].codes.to_list()
        if block_owner != owner
    ]
    return struct(
        args = [
            "--other=%s|%s|%s" % (block, path(generator), ",".join(modules))
            for block, generator, modules in others
        ],
        files = [generator for _, generator, _ in others],
    )

def _drawer_reference(info, path, draws = True):
    """The reference to a block's layout for a tool that draws it in its process.

    A block's stick diagram is `stick:` and then `field=value` pairs joined
    by `;`: its generator file's path, its label, its diagram's and its
    descriptor set's paths, its PDKs, Stick's programs' and pdk.proto's
    descriptor set's paths, the drawing program's, as `path` gives each,
    which the tool finds, and its `subcell_depth`, the levels of its
    subcells, which the tool draws
    (ledare/layout/references.py; ledare/layout/drawers/diagram_drawer.py,
    `DiagramLayout.of`). A block's procedural layout is `script:` and its
    pairs alike: its generator file's path, its label, its script's and its
    descriptor set's paths, its PDKs, the host's and the drawing
    program's paths and its `subcell_depth`, the levels of its script's subcells
    (ledare/layout/drawers/script_drawer.py, `ScriptLayout.of`).

    Args:
      info: The block's LedareBlockInfo, or a child's: its `layout`,
        `diagram`, `layout_script` and `generator`.
      path: The function that gives a File's path as the tool finds it.
      draws: Whether the tool draws the layout, and so runs the drawing
        program, which `files` then holds: a tool that reads the reference
        alone, as the matching check reads its generator, is given the
        program's path but not the program, so that an edit of the program
        reruns none of its actions (commit d5eedcf6d).

    Returns:
      A struct of `reference`, `files`, and `runfiles` (the drawing program's
      runfiles, such as the lowering program, when `draws` is true), which the
      tool's inputs or runfiles carry.
    """
    drawing = [(info.layout_script or info.diagram).draw] if draws and (info.layout_script or info.diagram) else []
    drawing_runfiles = [(info.layout_script or info.diagram).draw_runfiles] if draws and (info.layout_script or info.diagram) else []
    generator = info.generator
    script = info.layout_script
    if script:
        return struct(
            reference = "script:" + ";".join([
                "generator=" + path(generator),
                "block=" + script.block,
                "script=" + path(script.file),
                "descriptors=" + path(script.descriptors),
                "pdks=" + ",".join(script.pdks),
                "host=" + path(script.host),
                "draw=" + path(script.draw),
                "subcell_depth=%d" % script.subcell_depth,
            ]),
            files = [generator, script.file, script.descriptors, script.host] + drawing,
            runfiles = drawing_runfiles,
        )
    diagram = info.diagram
    if not diagram:
        fail("%s has no layout, a stick diagram or a procedural layout, that a tool would draw" % info.block)

    # A fixture whose layout its own program edits (`layout_edit`), which
    # only its layout action runs: a drawer in a tool's process refuses it,
    # as it would draw another layout
    # (ledare/layout/drawers/diagram_drawer.py, `DiagramLayout.edited`).
    edited = ["edited=true"] if info.layout_edit else []
    return struct(
        reference = "stick:" + ";".join([
            "generator=" + path(generator),
            "block=" + diagram.block,
            "diagram=" + path(diagram.file),
            "descriptors=" + path(diagram.descriptors),
            "pdks=" + ",".join(diagram.pdks),
            "declarations=" + path(diagram.declarations),
            "expand=" + path(diagram.expand),
            "pdk_descriptors=" + path(diagram.pdk_descriptors),
            "draw=" + path(diagram.draw),
            "subcell_depth=%d" % diagram.subcell_depth,
        ] + edited),
        files = [generator, diagram.file, diagram.descriptors, diagram.declarations, diagram.expand, diagram.pdk_descriptors] + drawing,
        runfiles = drawing_runfiles,
    )

def _child_layout_arguments(children, path):
    """The `--child-layout` arguments of a parent's `children`, at any depth.

    Each `--child-layout=<path>|<reference>`: the path of fields from
    the parent's parameters to a child's, "first", or "first.stage" for the
    child in the field `stage` of the child in `first`, and the reference
    to the layout of the child's target, a stick diagram or a script
    (`_drawer_reference`). A tool that draws the parent in its
    process draws with them the blocks that it places, each by the layout of
    the child whose target lays it out, as the parent's target declares its
    children, and theirs in turn (ledare/layout/child_cells.py,
    `child_layouts`), so that two blocks that the parent depends on, whose
    layouts lay out one schematic generator, as a block's and its low-offset
    variant's do, don't leave which draws a child in doubt.

    Args:
      children: Dict from a field to its child, as `_children_of` gives it.
      path: The function that gives a File's path as the tool finds it.

    Returns:
      A struct of `args`, a parent's before its children's, `files`,
      those that the diagrams' and the scripts' references name, and
      `runfiles`, those carried by their drawing programs.
    """
    args = []
    files = []
    runfiles = []
    level = [("", children)]

    # Starlark has no recursion: a level of the hierarchy a pass, as deep
    # as any block's hierarchy goes.
    for _ in range(100):
        if not level:
            break
        below = []
        for prefix, found in level:
            for field, child in found.items():
                if child.info.layout:
                    reference = _drawer_reference(child.info, path)
                    args.append("--child-layout=%s%s|%s" % (prefix, field, reference.reference))
                    files += reference.files
                    runfiles += reference.runfiles
                    below.append((prefix + field + ".", child.info.children))
        level = below
    if level:
        fail("a block's children are nested more than 100 deep")
    return struct(args = args, files = files, runfiles = runfiles)

def _arguments_file(ctx, args):
    """Writes `args` to `<label>.args`, one a line; returns the File.

    A runner reads such a file as `@<its path in the runfiles>`, with
    argparse, which splits it with `str.splitlines()`. A line can't carry an
    argument that is empty or has any character that that breaks a line at
    (`LINE_BREAKS` in listing.bzl), and the runner would read one that
    starts with `@` as the path of another file of arguments, from its
    working directory, so each fails the build.
    """
    for arg in args:
        problem = None
        breaks = [name for character, name in LINE_BREAKS.items() if character in arg]
        if not arg:
            problem = "is empty"
        elif breaks:
            problem = "is more than a line: it has %s" % breaks[0]
        elif arg.startswith("@"):
            problem = "the runner would read as the path of another file of arguments"
        if problem:
            fail("%s: a file of arguments, one a line, can't carry the argument %r, which %s" % (ctx.label, arg, problem))
    out = ctx.actions.declare_file(ctx.label.name + ".args")
    ctx.actions.write(out, "".join([arg + "\n" for arg in args]))
    return out

def _layout_reference_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    check_layout(info)
    check_process(info, ctx.attr.pdk)
    own = _drawer_reference(info, lambda file: _rlocationpath(ctx, file))
    out = _arguments_file(ctx, ["--layout=" + own.reference])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + own.files).merge_all(own.runfiles),
    )]

# The reference of a block's layout, `--layout=<reference>`, by which a test
# or a tool draws it in its process (`_drawer_reference`), with its files in
# the runfiles: what a fixture's tests read of the layout's reference, as a
# test's module that the build writes holds it.
_layout_reference = rule(
    implementation = _layout_reference_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
    },
)

def _spec_check(name, block, schematic, pdk, shard_count, layout = None, extracted = None, lvs = None, process_libraries = []):
    """A check of `block` against its spec on `pdk`: its reports and its tests.

    Its simulations and its reports come from the block's LedareBlockInfo at
    analysis time, and the cells that it measures from its layout's
    LedareLayoutInfo; what is chosen when BUILD files load, the shards, is
    given here. The reports are build actions, one a shard, which write a
    SpecReport whether or not the block meets its spec
    (ledare/spec/report.bzl); the test only reads them
    (ledare/spec/reading.py), so it is small whatever the check costs.
    The test reads them with what the block takes of Ledare's estimates
    on `pdk`, with why, and after layout by what it lists for `postlayout`
    there, from its arguments (`<name>_arguments`), which a rule writes
    from the block's LedareBlockInfo; the spec before layout takes no
    entries. `_spec_check_report` makes a second test of the reports,
    `<name>_report_text_test`.

    Args:
      name: The test, `<name>_<pdk>` or `<name>_<pdk>_postlayout`.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      schematic: The block's code without its layout's, `name_schematic`
        (`name_library_schematic`), which the programs that draw nothing
        depend on.
      pdk: The process, one of the block's.
      shard_count: The report's actions.
      layout: The block's `name_<pdk>_layout`, for a block with a layout,
        whose cells the check and its planning read, before layout and
        after it.
      extracted: The extracted netlist, for a check after layout.
      lvs: The LVS report of the layout, with `extracted`.
      process_libraries: The block's `_block_libraries` of the gradients'
        module that its spec of data assumes, which its `dut` program
        imports by name, where it has a spec.

    Returns:
      The label of its reports, `<name>_report`.
    """
    report = _spec_check_report(name, block, schematic, pdk, shard_count, layout, extracted, lvs, process_libraries)
    _spec_arguments(
        name = name + "_arguments",
        testonly = True,
        block = block,
        pdk = pdk,
        postlayout = bool(extracted),
        reports = report,
        tags = ["manual"],
    )
    data = ":" + name + "_arguments"
    _check_test(
        "postlayout" if extracted else "spec",
        name = name,
        size = "small",
        main_module = "ledare.spec.reading",
        args = ["@$(rlocationpath " + data + ")"],
        data = [data],
        deps = [Label("//ledare/spec:reading")],
    )
    return report

def _stress_coefficients(pdk):
    """The libraries of the coefficients of `pdk`'s stress estimates.

    Against them a program that reads a pool's sessions holds what they
    read back of what ngspice simulated of each finger's stress
    (ledare/sim/readback.py, `stress_estimates.coefficients`)."""
    return [
        Label("//ledare/pdk:%s_%s_coefficients" % (pdk, estimate))
        for estimate in estimates_of(pdk, "stress")
    ]

def _stress_coefficient_files(pdk):
    """The files of the coefficients of `pdk`'s stress estimates, by label.

    Each the part of its estimate that holds its coefficients alone, in the
    estimates' names' order, which a Rust program that reads a pool's
    sessions is given (`--stress-coefficients`), as it carries no PDK's
    files, and holds what they read back of what ngspice simulated of each
    finger's stress against."""
    return [
        Label("//ledare/pdk:%s_%s_coefficients_binpb" % (pdk, estimate))
        for estimate in estimates_of(pdk, "stress")
    ]

def _spec_check_report(name, block, schematic, pdk, shard_count, layout = None, extracted = None, lvs = None, process_libraries = []):
    """A spec check's simulations and reports, without the spec test.

    With the reports, their own test, `<name>_report_text_test`, which holds
    each report to Python's protobuf's text of what it holds, with which
    the runner's reports were written before the expectation core wrote
    their text (ledare/spec/report_text.py), so that every report that a
    build writes is held to it. As `_spec_check` takes its arguments; it
    returns the label of the reports, `<name>_report`.
    """

    # The program that writes what only Python builds of the block
    # (ledare/spec/dut), for the runner's planning and reports, which the
    # rules choose by the block's LedareBlockInfo, as the macro can't know a
    # variant's block's spec when BUILD files load. It imports the block's
    # code without its layout's (`schematic`) and its PDK's descriptor and
    # nothing else, but Ledare's estimates of a mismatch that the PDK's
    # models don't draw, which its samples deal, and of each finger's
    # stress that they leave out, which its extracted fingers take, each
    # its library (ledare/pdk/mismatch_estimates.py, stress_estimates.py),
    # so that an edit of one reruns its PDK's alone; and the gradients'
    # module that a spec of data assumes, which it imports by name
    # (`--process`). No PDK file and no copy of the models, and no scipy:
    # the runner, Rust, plans and reports, and the expectation core holds
    # scipy's quantiles, by which the reports bound their Monte Carlo
    # statistics, compiled in (ledare/spec/quantiles.rs). It depends on the
    # block's targets, not its sources: neither is in LedareBlockInfo (see
    # block_info.bzl).
    dut = name + "_block_under_test"
    py_binary(
        python_version = PYTHON_VERSION,
        name = dut,
        testonly = True,
        main_module = "ledare.spec.dut.dut",
        deps = [schematic, Label("//ledare/pdk:" + pdk + "_descriptor"), Label("//ledare/spec/dut")] + [
            Label("//ledare/pdk:%s_%s" % (pdk, estimate))
            for estimate in estimates_of(pdk, "mismatch") + estimates_of(pdk, "stress")
        ] + process_libraries,
        tags = ["manual"],
    )
    pool = name + "_simulations"
    spec_simulations(
        name = pool,
        testonly = True,
        block = block,
        pdk = pdk,
        dut = ":" + dut,
        layout = layout,
        extracted = extracted,
        lvs = lvs,
        models = Label("//ledare/pdk:" + pdk + "_models"),
        mismatch_models = Label("//ledare/pdk:" + pdk + "_mismatch_models"),
        cell_devices = Label("//ledare/pdk:" + pdk + "_cell_devices_binpb"),
        tags = ["manual"],
    )
    report = name + "_report"
    spec_report(
        name = report,
        testonly = True,
        block = block,
        simulations = ":" + pool,
        shards = shard_count,
        tags = ["manual"],
    )
    _check_test(
        "postlayout" if extracted else "spec",
        name = name + "_report_text_test",
        size = "small",
        main_module = "ledare.spec.report_text",
        args = ["$(rlocationpaths :" + report + ")"],
        data = [":" + report],
        deps = [Label("//ledare/spec:report_text")],
    )
    return ":" + report

def _spec_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    reports = ctx.files.reports
    listed = _listed_arguments(ctx, info, pdk, ["postlayout"]) if ctx.attr.postlayout else struct(args = [], files = [])
    out = _arguments_file(
        ctx,
        [_rlocationpath(ctx, report) for report in reports] +
        listed.args +
        estimate_reason_arguments(info.declined_estimates, info.estimate_overrides, [pdk], reads = ["mismatch", "stress"]),
    )
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + reports + listed.files),
    )]

# The arguments of a spec test, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ledare/spec/reading.py):
# the check's reports, one a shard; after layout, the target's extracted
# exceptions for `postlayout` on the process; and what the target takes of
# Ledare's estimates there, with why; from its LedareBlockInfo. With the
# reports and extracted exceptions in its runfiles.
_spec_arguments = rule(
    implementation = _spec_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
        # Whether the check is after layout, whose test reads `postlayout`.
        "postlayout": attr.bool(),
        # The check's `<name>_report`.
        "reports": attr.label(mandatory = True),
    },
)

def _children_cells(children):
    """The children's `name_cells` targets, which give their cells to a parent.

    A parent's layout action places the cells that its children's own
    layout actions drew (decisions/layout_library.md, "A placed block's cell
    is the one that its own layout drew, given to the parent as data,
    ..."): each child's `name_cells` gathers them from its `name_<pdk>_gds`
    on each of its processes, which is what the child's package gives of
    its layout to others, and fails to build, saying why, for a child that
    no other block may use (`_block_cells`). Every block has a `name_cells`,
    its cells none without a layout, so that a parent whose child has no
    layout, or none on one of the parent's processes, fails to build with
    the reason that its parameters and its layout give, rather than for a
    target that doesn't exist. The `_block` rule takes them, so that its
    LedareBlockInfo gives them to the parent's layout and to its variants'.

    Args:
      children: Dict from a field of the parent's parameters to the child's
        target.

    Returns:
      The targets' labels, each once.
    """
    found = []
    for child in children.values():
        label = native.package_relative_label(child)
        found.append(label.same_package_label(label.name + "_cells"))
    return _distinct(found)

def _children_circuits(children):
    """The children's `name_schematic_circuits`, which give their circuits.

    The front end's action of a parent whose schematic is a file, a
    script or a drawn schematic, reads each child's circuit from its
    schematic, which the child's
    `name_schematic_circuits` gathers from its `name_<pdk>_schematic_circuit`
    on each of its processes (`_block_circuits`), as `_children_cells`
    gives a parent its children's cells. The `_block` rule takes them, so
    that its LedareBlockInfo gives them to the parent's actions and to its
    variants'.

    Args:
      children: Dict from a field of the parent's parameters to the child's
        target.

    Returns:
      The targets' labels, each once.
    """
    found = []
    for child in children.values():
        label = native.package_relative_label(child)
        found.append(label.same_package_label(label.name + "_schematic_circuits"))
    return _distinct(found)

def _children_views(children):
    """The children's `name_schematic_views`, which give their view inputs.

    Gathered in `_BlockSchematicViewsInfo` apart from `_BlockCircuitsInfo` so
    that child scenes and declarations reach only the parent's (and its
    variants') `_schematic_view` actions, never its circuit or front end.

    Args:
      children: Dict from a field of the parent's parameters to the child's
        target.

    Returns:
      The targets' labels, each once.
    """
    found = []
    for child in children.values():
        label = native.package_relative_label(child)
        found.append(label.same_package_label(label.name + "_schematic_views"))
    return _distinct(found)

def _label_texts(targets):
    """`targets`, a dict from a key to a label, each label as one text.

    The text is `//<package>:<name>` in the main repository, so that two
    spellings of one label compare equal: `":inverter"` and
    `"//blocks/buffer:inverter"` are one label in that package.

    Args:
      targets: Dict from a key to a label, as a BUILD file writes it.

    Returns:
      The dict, each label as its text.
    """
    texts = {}
    for key, target in targets.items():
        label = native.package_relative_label(target)
        texts[key] = str(label) if label.repo_name else "//%s:%s" % (label.package, label.name)
    return texts

# The kinds of the targets of a package that the descriptor set of a
# schematic file's module gathers from (`_module_descriptors_deps`).
_PROTO_KINDS = [
    "proto_library",
    "py_proto_library",
]

def _module_descriptors_deps(deps):
    """What the descriptor set of a schematic file's module is gathered from.

    The module, `<stem>_schematic_module`, is in the code of each block of
    the package that names the file, so a dependency that reaches such a
    block's code would make a cycle: a block whose `deps` name the code of
    another block of the file, declared before it, as the OTA's
    `ota_low_offset` named `:ota_schematic` while its generator was the
    OTA's Python. So the set is gathered from the
    block's `deps` of other packages, and from those of its own package that
    are proto libraries declared above it, which the parameters message is
    in; never from a block's code, nor from its children, whose protos the
    parameters' proto imports.

    Args:
      deps: The block's `deps`.

    Returns:
      Those of `deps` that the set is gathered from, as written.
    """
    found = []
    for dep in deps:
        label = native.package_relative_label(dep)
        if label.repo_name != native.repo_name() or label.package != native.package_name():
            found.append(dep)
            continue
        rule = native.existing_rule(label.name)
        if rule and rule["kind"] in _PROTO_KINDS:
            found.append(dep)
    return found

def _distinct(labels):
    """`labels` without repeats, each by its first spelling.

    A list of labels in an attribute must have none: `":inverter"` and
    `"//blocks/buffer:inverter"` are one label in that package.
    """
    found = {}
    for label in labels:
        key = str(native.package_relative_label(label))
        if key not in found:
            found[key] = label
    return found.values()

def _check_exceptions(name, processes, exceptions, unfinished):
    """Validate `exceptions` and `unfinished` attributes at BUILD load time."""
    if type(unfinished) != "list":
        fail("unfinished: %s's unfinished is a %s, not a list of PDK names" % (name, type(unfinished)))
    seen = {}
    for pdk in unfinished:
        if type(pdk) != "string":
            fail("unfinished: %s's unfinished contains %r, not a PDK name" % (name, pdk))
        if pdk in seen:
            fail("unfinished: %s lists %s more than once" % (name, pdk))
        seen[pdk] = True
        if pdk not in processes:
            fail("unfinished: %s names %s, which isn't one of its processes (%s)" % (name, pdk, ", ".join(processes)))
    if exceptions == None:
        if unfinished:
            fail("unfinished: %s sets unfinished without exceptions: set exceptions" % name)
        return
    if type(exceptions) != "string" or not exceptions:
        fail("exceptions: %s's exceptions must be a non-empty string naming a .txtpb file or a ledare_exceptions target in this package" % name)
    label = native.package_relative_label(exceptions)
    if label.repo_name != native.repo_name() or label.package != native.package_name():
        fail("exceptions: %s's exceptions (%r) must be a file or a ledare_exceptions target in this package (//%s)" % (name, exceptions, native.package_name()))

    # A file that it alone reads is a `.txtpb` file; any other label is a
    # `ledare_exceptions` target, which its extraction's rule checks.
    if label.name.endswith(".txtpb") and native.existing_rule(label.name):
        fail("exceptions: %s's exceptions (%r) must be a direct source .txtpb file in this package, not a rule target" % (name, exceptions))

def _facts_and_extraction(name, processes, has_layout, has_spec, unfinished, exceptions):
    """Declare a block's or a variant's facts, and its exceptions' extraction.

    Every target has `name_facts`, which a `ledare_exceptions` that lists it
    reads; one that names exceptions, a file or a `ledare_exceptions`
    target, has `name_exceptions_extract` too.

    Args:
      name: The block's or the variant's name.
      processes: Its processes.
      has_layout: Whether it has a layout.
      has_spec: Whether it has a spec.
      unfinished: The processes on which it is declared unfinished.
      exceptions: The exceptions that it names, or None.

    Returns:
      The label of its extraction, or None where it names no exceptions.
    """
    _facts(
        name = name + "_facts",
        target = name,
        processes = processes,
        has_layout = has_layout,
        has_spec = has_spec,
        unfinished = unfinished,
        exceptions = str(native.package_relative_label(exceptions)) if exceptions != None else "",
        # A `ledare_exceptions` target, a symbolic macro of //ledare, names
        # it by a label that it derives, which is checked from //ledare.
        visibility = [Label("//ledare:__pkg__")],
    )
    if exceptions == None:
        return None
    _exceptions_extract(
        name = name + "_exceptions_extract",
        exceptions = exceptions,
        facts = ":" + name + "_facts",
        visibility = ["//visibility:private"],
    )
    return ":" + name + "_exceptions_extract"

# What may use an unfinished target's library, `name_library`, beside its
# own package: scratch code, and Ledare's tests on real blocks, which take
# a block as a specimen rather than rely on its results (decisions/
# blocks.md, "Tests of Ledare that need real blocks are in
# framework_tests.").
_UNFINISHED_USERS = [
    Label("//framework_tests/private:__subpackages__"),
    Label("//scratch:__subpackages__"),
]

def _library(name, package, visibility, spec = True, unsimulated = {}, unfinished = [], exceptions = None):
    """The target that returns the LedareBlockInfo of a block or a variant.

    It is `name`, unless the block lists a shortfall that marks it
    unfinished (`unfinished`), has no spec (`spec`), so that nothing can
    judge it, or leaves its spec's Monte Carlo or gradients unsimulated
    (`unsimulated`), so that nothing judged its statistics: it isn't
    finished, so no other block may build on it, which would hide what
    only its exceptions or BUILD file records. `name` is then a target
    that fails to build, giving the reason, and this is `name_library`,
    which only its package, scratch code and framework_tests can use
    (`_UNFINISHED_USERS`).

    Args:
      name: The block's or the variant's name.
      package: Its package.
      visibility: The visibility of `name`.
      spec: Whether it has a spec.
      unsimulated: What its spec checks leave out, by kind, with why.
      unfinished: Processes declared unfinished when `exceptions` is set.
      exceptions: The target's exceptions file path, if any.

    Returns:
      The target's name and its visibility.
    """
    reasons = []
    if unfinished:
        reasons.append("is unfinished on %s: its exceptions file, %s, lists what a foundry or its use rejects, so no other block can use it until that is fixed" % (
            ", ".join(sorted(unfinished)),
            exceptions,
        ))
    if not spec:
        reasons.append("has no spec, so nothing can judge it, and no other block can use it until it has one; see spec in its BUILD.bazel")
    if unsimulated:
        reasons.append("leaves its spec's %s unsimulated, so nothing has judged its statistics, and no other block can use it until they run; see unsimulated in its BUILD.bazel" % unsimulated_words(unsimulated))
    if not reasons:
        return name, visibility
    library = name + "_library"
    reason = "//%s:%s %s. (Scratch code and framework_tests can use :%s.)" % (
        package,
        name,
        "; and it ".join(reasons),
        library,
    )
    _unusable(
        name = name,
        reason = reason,
        # Not built by `bazel build //...`, only by what needs it.
        tags = ["manual"],
        visibility = visibility,
    )

    # And its code without its layout's, which another block would use as it
    # would `name`, and `name_library_schematic` is.
    _unusable(
        name = name + "_schematic",
        reason = reason.replace(":%s.)" % library, ":%s_schematic.)" % library),
        tags = ["manual"],
        visibility = visibility,
    )
    return library, _UNFINISHED_USERS

def ledare_block(
        name,
        srcs = [],
        schematic = None,
        parameters_type = None,
        spec = None,
        parameters_files = {},
        requirements_files = {},
        parameters = {},
        requirements = {},
        layout = None,
        layout_edit = None,
        exceptions = None,
        unfinished = [],
        unsimulated = {},
        declined_estimates = {},
        estimate_overrides = {},
        children = {},
        deps = [],
        size = "small",
        shard_count = 1,
        simulations = None,
        visibility = None,
        layout_golden = None,
        subcell_depth = None,
        golden_spdx = None):
    """An IC block: its code, and tests that check it against its spec.

    Creates:

    * `name`: the block, for other blocks to use: a rule that forwards the
      block's code (`name_code`), so that what depends on it imports the code as
      from a py_library, and returns LedareBlockInfo (see block_info.bzl), what
      the block's checks are built from. If the block is unfinished, listing on
      any PDK a shortfall of a check that marks it so (`drc`, a hazard that a
      deck answers, `tap_distance`, `device_sizes` or `postlayout`; see
      `exceptions` and `unfinished`), has no spec, or leaves its spec's Monte
      Carlo or gradients unsimulated (`unsimulated`), it is instead a target
      that fails to build, giving the reason, so that no other block can use
      it; the block is then `name_library`, which only the block's own package,
      scratch code (`//scratch/...`) and Ledare's tests on real blocks
      (`//framework_tests/private/...`) can use.
    * `name_schematic`: the block's code with its children's
      `name_schematic`, `name_schematic_code`, forwarded with its
      LedareBlockInfo, on which the programs of its checks that draw
      nothing depend; `name_library_schematic` where `name` is
      `name_library`, as `name_schematic` then fails to build too.
    * `name_code`: the py_library of the block's code, private to the
      package, which `name` forwards. Of a spec of data, neither `name_code`
      nor `name_schematic_code` carries its files nor the libraries that
      import them as a spec's class, which reach only the actions that read
      them (decisions/specs.md, "A spec of data reaches only the actions that
      read it, ...").
    * `name_spec_deps`: of a spec of data, those libraries, the module that
      imports its files as a spec's class (ledare/spec/data_spec.py) and the
      gradients' module that `spec_of_data` names, which its LedareBlockInfo
      names and the programs that read the spec depend on, through
      `name_spec_libraries` (`_block_libraries`); a spec check's `dut`
      program depends on the gradients' module alone,
      `name_process_library`.
    * `name_data_spec`: of a spec of data, its files in one,
      `name_data_spec.binpb` (ledare/spec/runner/runner.bzl,
      `spec_data`), which the sweep imports as a spec's class by the
      reference `ledare.spec.data_spec:<its path in the runfiles>`, and
      the runner's actions read as its files.
    * `name_hooks_spec`: of a spec of data, its hooks,
      `name_hooks_spec.binpb` (`hooks_spec`), what its class reads alone,
      which every other program that imports the class imports by the
      block's LedareBlockInfo's `spec`, as an input of its own
      (`spec_file`).
    * `name_measurement_types`: the measurement types' libraries, which
      the block's sweep runs in its process (ledare/spec/data_run.py): of
      a spec of data, those that the bench instantiates; else none.
    * `name_<pdk>`: for each of the block's PDKs, the keys of
      `parameters_files` and `parameters`, unless the block has no spec, a
      test that the block meets its spec on that PDK, with its
      requirements for that PDK (`name_<pdk>_requirements`). It reads the
      check's reports, `name_<pdk>_report`, build actions (one a shard,
      `name_<pdk>_report_<shard>.txtpb`) that build the block for that
      PDK and check it against the spec, writing a SpecReport textproto
      whether or not it meets it, the runner's; the test prints each failed
      measurement and error, and fails on any (ledare/spec/reading.py).
      With a layout, the spec's tests can measure the layout that it
      draws (`layout().area`), whose cells the reports and the planning
      of their simulations read from `name_<pdk>_layout`, so that a
      layout that can't be drawn fails them to build (decisions/specs.md,
      "Area, power and delay"). Rules build its simulations
      (`name_<pdk>_simulations`) and its reports from the LedareBlockInfo
      of `name`, or of `name_library` for an unfinished block, and the
      layout's LedareLayoutInfo.
    * `name_<pdk>_requirements`: for each PDK, the deterministic binary proto
      (`name_<pdk>_requirements.binpb`) that every target of the block reads,
      built by `//ledare/params:merge_parameters --kind=requirements` from
      Stage-1 compiled `requirements_files` (if any) with inline
      `requirements` merged over it, after checking required fields, bounds,
      and quantities against the spec's requirements message, or from none,
      which only a spec of `NoRequirements` accepts.
    * `name_<pdk>_requirements_binary`: alias to `name_<pdk>_requirements`
      (when the block has a spec).
    * `name_<pdk>_parameters`: for each PDK, the block's deterministic binary
      proto (`name_<pdk>_parameters.binpb`), as its targets use them: built by
      `//ledare/params:merge_parameters --kind=parameters` from Stage-1
      compiled `parameters_files` (if any) with inline `parameters` merged
      over it and a parent's children's `.binpb` parameters filled in, so
      that a comment-only edit of the raw `.txtpb` reruns Stage 1 alone.
    * `name_<pdk>_parameters_binary`: alias to `name_<pdk>_parameters`.
    * `name_<pdk>_parameters_file_binary` and
      `name_<pdk>_requirements_file_binary`: for each PDK that provides a
      raw `parameters_files` or `requirements_files` `.txtpb` input (and a
      declared `parameters_type` or `spec`), Stage 1 compiling that raw
      `.txtpb` input to deterministic binary (`name_<pdk>_parameters_file.binpb`,
      `name_<pdk>_requirements_file.binpb`) via `tools/proto/binary_proto.bzl`
      with `allow_partial = True` and `allow_extensions = True` (or passing
      through a `.binpb` input via symlink), shared by Stage 2 and
      `name_<pdk>_parameters_view`.
    * `name_<pdk>_schematic_circuit`: for each PDK, the block's circuit
      from its schematic file, `name_<pdk>_schematic_circuit.binpb` (a
      binary Package), and `name_<pdk>_net_images.binpb` (a binary NetImages),
      the images of its nets under its schematic's pairs, built by two Rust
      actions that run no Python of the block's: its front end's (the scripts'
      host for a script and `schi_declarations` for a drawn schematic), which
      reads the file on `name_<pdk>_parameters_binary` and the children's
      circuits and writes `name_<pdk>_declarations.binpb` (the target's
      `declarations` output group), and the finish's, which writes the circuit
      and images from them and the PDK's descriptor
      (ledare/schematic/procedural/script.bzl).
    * `name_<pdk>_schematic_render` and `name_<pdk>_schematic_view`: the
      block's drawing and its symbol as SVG and PNG files, and an interactive
      page of its drawing and its intents, `name_<pdk>_schematic_view.html`
      (the view alone, for a page that holds several, in its `fragment` output
      group). Tagged "manual". A script states no drawing, so a `.schi.star`
      block's view fails analysis, saying so. See "Rendering and geometry
      tools" and "The interactive view" in docs/schematic_format.md.
    * `name_schematic_circuits`: the circuits of
      `name_<pdk>_schematic_circuit` on each of its PDKs, which the `name`
      of a block whose schematic file names it as a child depends on, as
      on `name_cells`.
    * `name_schematic_views`: the schematic view inputs (scene,
      declarations, `.schi` file and children, transitively) on each of its
      PDKs, carried in a provider of its own so that only a parent's (and
      its variants') `name_<pdk>_schematic_view` reads them.
    * `name_parameters`: the block's parameters library, for the tests and
      binaries that read its parameters and requirements. It is a module,
      `name_parameters.py`, which a rule writes from the LedareBlockInfo of
      `name` (`name_parameters_module`), with `name_<pdk>_parameters` and
      `name_<pdk>_requirements` in its runfiles, and which imports the
      block's generator and spec, by whose messages ty types its members
      (see ledare/parameters_library.py): `PROCESSES`;
      `parameters(process)` and `requirements(process)`, each a message of
      its own, parsed from the built file on each call (the spec's
      requirements message, `NoRequirements` for a spec that declares
      none; a block without a spec has no `requirements`); and
      `parameters_file(process)` and `requirements_file(process)`, the
      files in the runfiles, for a tool that reads a file. It is testonly, as no block's code
      may read files (the purity test refuses its import too), and its
      visibility is `name`'s, or for a block that isn't finished,
      `name_library`'s.
    * `name_description`: the block's description, for the tests and tools
      that read it with ledare/block.py (`block.load("//<package>:<name>")`):
      a testonly library of the block's code and the loader, with
      `name_description.binpb` in its runfiles, which a rule writes from
      the LedareBlockInfo of `name` (`name_library` for a block that isn't
      finished), naming its generator file and its built parameters and
      requirements on each process, which it carries too. Its visibility is
      `name_parameters`'.
    * `name_<pdk>_children`: for each PDK, a test that the block's
      schematic and the benches of its spec place other blocks' modules
      only at its children's parameters, so for a block that names no
      children, none (see ledare/children.py). An undeclared instance
      takes no entry in `exceptions`: declaring a variant is the fix. It
      simulates nothing: it builds each measurement's first stage at each
      condition, and the operating point at the nominal one, so a later
      stage, or an operating point at another condition, must not place a
      block that these don't. A rule writes its arguments
      (`name_<pdk>_children_arguments`) from the LedareBlockInfo of `name`,
      which names the children, and of the blocks that it depends on.
    * `name_purity`: a test that the block's code has no side effects.
    * `name_circuit_parity_test`: a test that the circuit's library in
      Rust answers `name_<pdk>_schematic_circuit` on each PDK as the
      Python does, as it is and scrambled (ledare/circuit/parity/parity.py),
      whichever language wrote it.
    * From the schematic file (`schematic = "<block>.schi"` or
      `"<block>.schi.star"`):
      `name_parameters_descriptors`, the descriptor set of the protos of
      the block's `deps` and children, which its parameters are read by;
      `<stem>_schematic_module`, the file's target, which the first block
      of the package that names the file makes and a later one shares,
      the Python module of the file's generator, `<stem>.py` in the
      package, which the block's code holds for the Python that imports a
      generator, its layout, bench and tests
      (ledare/schematic/procedural/generated_module.py), written from
      `<stem>_schematic_descriptors`, the descriptor set of the first
      block's proto libraries of the package, declared above it, and its
      `deps` of other packages, which reaches no block's code;
      `name_generator.binpb`, which `name` writes, the block's generator
      file, which the framework's programs and the drawers read
      (ledare/schematic/procedural/generator_file.py); and
      `name_generated_module_test`, a test that on each PDK the circuit
      that the block's generator builds from its parameters, both read
      through its description, is, byte for byte, the one that
      `name_<pdk>_schematic_circuit` wrote
      (ledare/schematic/procedural/generator_circuits.py).
    * With a stick diagram (`layout = "<block>.stk"`):
      `name_parameters_descriptors`, the descriptor set of the protos of
      the block's code, which types the diagram; `name_<pdk>_stick`, for
      each PDK, what the actions that draw the layout from the diagram wrote
      before they drew it, the rows' declarations and the statements that
      they draw by, the rows placed and the expansion, as text too
      (ledare/layout/stick/diagram.py); `name_<pdk>_choices`, for each PDK,
      what each of its drawings' lowerings chose, the block's own and each
      subcell's, in the diagram's names, as text, with the statements that
      would state its rooms and its gaps (ledare/layout/stick/
      choices.proto); and `name_stick_edit`, a binary
      that makes a track edit on the diagram in the source tree
      (stick_format.md, "Editing tracks"), checked against the block's own
      parameters on each of its PDKs: `bazel run :name_stick_edit --
      [--in-place] move TRACK --above=OTHER` (ledare/layout/stick/edit.py).
    * With a procedural layout (`layout = "<block>.stk.star"`):
      `name_parameters_descriptors`, the descriptor set of the protos of
      the block's code, by which the host reads its parameters; and
      `name_<pdk>_layout_script`, for each PDK, what the host's action
      wrote before the layout was drawn, the rows' declarations, the
      statements that they draw by, the rows placed and the `Expanded`,
      and its outputs as text (docs/procedural_layouts.md).
    * `name_signoff_imports_test`: a test, judged when the build is
      analysed, that the programs of its checks
      that don't load a PDK's sign-off file, its spec checks' programs
      that build the block under test and the voltage check's, carry none of
      signoff.proto's generated code, whose edit
      would otherwise rerun them (ledare/dependency_test.bzl).
    * `name_check_imports_test` and `name_planner_imports_test`: tests,
      judged when the build is analysed, that the programs of its checks
      that draw nothing carry no PDK's files nor Ledare's copies of the
      models, nor its layout's file, what draws a diagram or a script, the
      routing or HiGHS; and that its spec checks' programs that build the
      block under test carry no scipy.
    * `name_judging_imports_test`: a test, judged when the build is
      analysed, that no program of its actions, its layout's and its
      render's, its checks' reports' and theirs before them, contains a
      library tagged `judges`, a test's judging code, nor names the source
      of one that //ledare:judges lists.
    * `name_signoff_table`: a binary that renders the block's sign-off
      table: on each PDK, a line per check that a foundry's sign-off asks
      for, but those that the PDK can't support in the block, rated OK, Not
      OK, Unchecked or Unsupported, what came of it and what checked the
      block, from every check's report, the PDK's answers to what sign-off
      checks and what the block lists (the crate signoff_table,
      ledare/signoff/table). `bazel run` it to print the
      table, which it builds the reports for first, or with `--
      --output=<path>` to write it there, and `--data=<path>` to write
      its data, a `SignoffTable`; no table is in the source tree.
      A rule writes its arguments (`name_signoff_table_arguments`) from the
      LedareBlockInfo of `name` and the reports.
      `name_signoff_table_launcher`, tagged `ledare_table`, writes it as
      `name_signoff.md` at the package of the directory that
      `//ledare/tables:render` gives it (ledare/tables/tables.bzl).
      `name_signoff_table_consistency_test` holds its markdown and its
      data to the table that the crate composes, and the data's words to
      its structure.
    * `name_<pdk>_signoff_data`: for each PDK, a private `manual` target whose
      action (`LedareSignoffData`) writes `name_<pdk>_signoff_data.binpb`,
      the binary `SignoffTable` protobuf for that PDK alone from every
      check's report for that PDK, as the sign-off view's data.
    * `name_<pdk>_signoff_view`: for each PDK, a `manual` target whose action
      (`LedareSignoffView`) writes `name_<pdk>_signoff_view.html`, the
      interactive sign-off view rendered from `name_<pdk>_signoff_data` (plus
      its composable fragment, `name_<pdk>_signoff_view_fragment.html`, in its
      `fragment` output group).
    * `name_<pdk>_info_view`: for each PDK, a `manual` target whose action
      (`LedareInfoView`) writes `name_<pdk>_info_view.html` (plus its
      composable fragment in its `fragment` output group), composing the
      block's available views for that PDK — Schematic (first and active by
      default for drawn `.schi` blocks), Parameters & Requirements, Layout,
      Spec, and Signoff — under one top-level tab bar
      (`//ledare/view/tabs:tab_view`).
    * `name_qualification_table`: unless the block has no spec, a binary
      that renders its qualification table, the datasheet of the spec
      checks' reports (ledare/spec/datasheet.py) on every PDK, before
      layout and after it, which it reads from their actions; for a block
      that lists a post-layout shortfall, the table shows it as it fails.
      `bazel run` it to print the table, which it builds the reports for
      first, or with `-- --output=<path>` to write it there.
      `name_qualification_table_launcher`, tagged `ledare_table`, writes it
      as `name_qualification.md` at the package of the directory that
      `//ledare/tables:render` gives it.
    * `name_sweep`: a binary that checks variants of the block's parameters
      against its spec, through layout, the sign-off checks and
      post-layout simulation if the block has a layout, and reports the
      cells that a variant places that no target declares, which
      `name_<pdk>_children` would fail for. See
      docs/sweeps.md. A rule writes its arguments
      (`name_sweep_arguments`) from the LedareBlockInfo of `name`, or of
      `name_library`, and of the blocks that it depends on.

    With a layout, also for each PDK:

    * `name_<pdk>_layout`: the layout, `name_<pdk>.gds`, and its cells as
      data, `name_<pdk>_cells.binpb` (a binary Library, whose cells report
      the dummy transistors they draw); the golden test's canonical form
      of it, `name_<pdk>_drawing.binpb` (a binary Drawing,
      ledare/layout/golden.proto); the netlist that LVS compares it
      with, `name_<pdk>.spice`, the schematic's with the cells' dummies
      and each MIM capacitor that its cell turns a quarter with its width
      and length swapped (see ledare/layout/dummies.py and
      devices/turned.rs); and
      its circuit,
      `name_<pdk>_circuit.binpb` (a binary Package). A rule draws it from
      the diagram or the script at the parameters on the PDK, which it reads
      from `name`'s LedareBlockInfo, and returns them as LedareLayoutInfo
      (ledare/layout/layout.bzl), from which the rules below read them:
      the checks that measure the layout read what it drew rather than
      drawing it again, and a layout that can't be drawn fails it and
      them.
    * `name_<pdk>_lvs_report`: LVS of the layout against the schematic, a build
      action: its LvsReport, `name_<pdk>_lvs_report.binpb`, and netgen's
      report, `name_<pdk>_lvs.report`. It succeeds whether or not they match.
    * `name_<pdk>_drc_report`: DRC of the layout with the decks that the
      PDK's descriptor names, two build actions, the DRC package's run of
      its decks and the adapting of its report (ledare/signoff/drc's
      `drc_adapt`): its DrcReport,
      `name_<pdk>_drc_report.binpb`, with each deck, its kind and
      options and what each found, its rules by their names, and
      KLayout's report of where each violation is,
      `name_<pdk>_drc_files/drc.lyrdb`. It succeeds whether or not the
      layout passes, and fails, with the decks' logs, where a deck does.
    * `name_<pdk>_drc` and `name_<pdk>_lvs`: tests that the layout passes DRC
      and LVS (the tests' Rust programs, ledare/signoff/answers_tests and
      signoff/reading_tests). Each
      reads its report, prints it, and writes it as a DrcReport or
      LvsReport textproto to the test's undeclared outputs, with KLayout's
      `drc/drc.lyrdb` or netgen's report. Rules write their arguments
      (`name_<pdk>_drc_arguments`, `name_<pdk>_lvs_arguments`) from DRC's
      LedareDrcInfo and LVS's LedareLvsInfo, the DRC test's with what the
      block lists for `drc` and for the hazards that a deck answers on
      the PDK (`antenna`), from the LedareBlockInfo of `name`. The DRC
      test passes when exactly the listed rules fail, each under its key:
      it tells a hazard's rules from DRC's own by the PDK's answer to the
      hazard (`Signoff` in ledare/pdk/signoff.proto), from the PDK's
      sign-off file in its runfiles (`//ledare/pdk:<pdk>_signoff`).
    * `name_<pdk>_extraction`: the netlist extracted from the layout, with
      parasitic capacitances and wire resistance, and with the schematic's
      net names, `name_<pdk>_extracted.spice`. It runs at the same time as
      LVS.

    Each of the checks below is, as DRC is, a build action that writes its
    report, binary, `name_<pdk>_<check>_report.binpb`, whether or not the
    layout passes, without what the block lists, and a small test that reads
    it (the tests' Rust program, signoff/reading_tests, or the tests'
    answers program, signoff/answers_tests, for DRC's and the sign-off
    checks', whose
    verdicts read the PDK's answers, programs that contain no action's code
    and that no action's contains), judges it by what the
    block lists in its `exceptions` file, prints it and writes it,
    marked, as textproto to the test's undeclared outputs; so the check runs
    once, for its test and for anything else that reads its report, and
    editing what the block lists reruns only the test. The actions run on
    one CPU, with no deadline of their own: a command's outer timeout stops
    one that hangs (decisions/signoff.md, "Every check of a layout is a
    build action that writes its report, ...").

    * `name_<pdk>_signoff`: a test of the hazards of the PDK's catalogue
      (`Pdk.signoff`) that Ledare's checks answer from the cells and the
      circuit that `name_<pdk>_layout` drew, the tap distance, the well
      bias, the tap contacts, the butted taps, the source's distance to
      its taps, the guard rings, the U-shaped diffusion, the contact
      coverage, the redundant cuts, the matched cuts, the MOS capacitors'
      gate area, the speed-critical fanout and the routing over resistors
      (see ledare/signoff), but for the items that the target's `exceptions`
      file lists for `tap_distance`, `well_bias`, `tap_contacts`,
      `butted_taps`, `source_tap_distance`, `guard_rings`,
      `u_shaped_diffusion`, `contact_coverage`, `redundant_cuts`,
      `matched_cuts`, `mos_capacitor_area`, `speed_critical_fanout` and
      `routing_over_resistors`. It reads
      the SignoffReport of `name_<pdk>_signoff_report`, which Ledare's
      program (`//ledare/signoff:report`) writes, the same for
      every block, says which of those checks found nothing, and lists the
      hazards that the PDK answers as unchecked. A rule writes the test's
      arguments (`name_<pdk>_signoff_arguments`) from the report and the
      LedareBlockInfo of `name`.
    * `name_<pdk>_symmetry`: a test of explicit electrical intents: equality of
      mirror-related parasitics where ParasiticSymmetry requests it, and the
      wiring drops/coupling requested for matched groups, the drops at the
      typical DC state that the spec declares (see ledare/signoff/symmetry/mirror.py),
      but for the shortfalls that `known_violations` lists for `symmetry` and
      `drops`; or, where its target's `unchecked` names `drops`, with the drops
      unchecked. It reads the SymmetryReport of `name_<pdk>_symmetry_report`,
      which says what the spec declares, which the test holds the opt-out to.
      Rules build the check's simulations (`name_<pdk>_symmetry_simulations`),
      which its planner plans (ledare/signoff/symmetry:plan_rust), its
      readings (`name_<pdk>_symmetry_readings`, of
      ledare/signoff/symmetry:read_rust), and its report, which the check's
      Rust program writes (ledare/signoff/symmetry:symmetry_report), each
      program one for every block and PDK, from the LedareBlockInfo of
      `name` and the layout's LedareLayoutInfo, and the test's arguments
      (`name_<pdk>_symmetry_arguments`) from the report and the LedareBlockInfo
      of `name`.
    * `name_<pdk>_matching`: a test that the layout does what the geometric
      intents of the schematic's matched groups ask of it, and of the blocks it
      places, measured from the transistor fingers of the cells that
      `name_<pdk>_layout` drew (see ledare/signoff/matching/report.rs), but for the
      rules that `known_violations` lists for `matching`. It reads the
      MatchingReport of `name_<pdk>_matching_report`, which the check's program
      (ledare/signoff/matching:matching_report) writes. A placed block's shortfall that
      the cell its own matching test checks has by itself is that test's;
      the check knows those cells from the layout and parameters of every
      block that the block depends on. The test fails for a cell placed
      that another block's code made and that no test of its own checks,
      which only a module of the block's own code may be, the check knowing
      whose code each is from those blocks, as the children test does: it
      draws those blocks' cells in its process, to compare them with those
      placed. Rules write the report's arguments from the LedareBlockInfo
      of `name` and of those blocks, and the layout's LedareLayoutInfo, and
      the test's (`name_<pdk>_matching_arguments`) from the report and the
      LedareBlockInfo of `name`.
    * `name_<pdk>_electromigration`: a test that the current in the layout's
      wires and cuts, at each DC state and over each activity's period that
      the block's spec declares, at every MOSFET corner with every passive
      corner and each supply that the use's requirements state (a field of
      type `ledare.Lifetime`), is within the PDK's limits at the
      junction temperature that they state, but for the shortfalls
      that `known_violations` lists for `electromigration`; or, where its
      target's `unchecked` names `electromigration`, that it is unchecked
      (see ledare/signoff/electromigration). It reads the
      ElectromigrationReport of `name_<pdk>_electromigration_report`,
      which measures the cells and the circuit that `name_<pdk>_layout`
      drew and says what the spec declares, which the test judges, needing
      none of the block's code.
      Rules build the check's simulations
      (`name_<pdk>_electromigration_simulations`), which its planner plans
      (//ledare/signoff/electromigration:plan_rust, one for every block and
      PDK), and its report, which its
      report's program writes (signoff/electromigration/electromigration_report.rs),
      from the
      LedareBlockInfo of `name` and the layout's LedareLayoutInfo,
      and the test's arguments (`name_<pdk>_electromigration_arguments`)
      from the report and the LedareBlockInfo of `name`.
    * `name_<pdk>_voltages`: a test that the voltages across each device's
      terminals are within the PDK's figures (`Pdk.signoff.voltages` in
      ledare/pdk/pdk.proto), at the supplies that the use's requirements
      state for its lifetime: the highest supply against each class of the
      block's devices, and each device's terminals at each DC state that the
      spec declares and over each of its activities' periods, at every
      condition of the electromigration check's pool, from whose simulations
      it reads them, simulating none of its own, the activities' judged as
      the DC states' are, but by the block's own figure for a class's
      transients where its exceptions file gives one (`transient_figure`);
      but for the shortfalls
      that `known_violations` lists for `voltages`, or, where its target's
      `unchecked` names `electromigration`, whose opt-out it follows, that
      it is unchecked (see
      ledare/signoff/voltages/voltages.rs). It reads the VoltagesReport of
      `name_<pdk>_voltages_report`, which its own program writes
      (ledare/signoff/voltages/voltages_report.rs), from the LedareBlockInfo of `name`, the
      layout's circuit and the electromigration check's pool; and its
      arguments (`name_<pdk>_voltages_arguments`) from the report and the
      LedareBlockInfo of `name`.
    * `name_<pdk>_resistor_currents`: a test that each resistor's current
      per um of its width is within the PDK's figure (`Signoff.resistor_currents`,
      from the PDK's sign-off file), at each DC state that the spec declares,
      at every condition of the electromigration check's pool, from whose
      simulations it reads them, with their peaks over the activities'
      periods reported unchecked; but for the shortfalls that
      `known_violations` lists for `resistor_currents`, or, where its
      target's `unchecked` names `electromigration`, whose
      opt-out it follows, that it is unchecked (see
      ledare/signoff/resistor_currents/resistor_currents.rs). It reads the
      ResistorCurrentsReport of `name_<pdk>_resistor_currents_report`, which
      its own program writes (ledare/signoff/resistor_currents/resistor_currents_report.rs), as the
      voltage test reads its own.
    * `name_<pdk>_preferred_resistor_currents`: the same test of the
      current per um that the PDK prefers, a guideline
      (`Signoff.preferred_resistor_currents`, SKY130's "preferred use" of
      res_high_po), for the shortfalls that `known_violations` lists for
      `preferred_resistor_currents`, or, where its target's `unchecked`
      names `electromigration`, whose opt-out it follows, that it is
      unchecked. It reads the ResistorCurrentsReport of
      `name_<pdk>_preferred_resistor_currents_report`, which its own
      program writes (resistor_currents_report.rs, of its hazard).
    * `name_<pdk>_high_voltage_wells`: a test that every well on a net above
      the PDK's voltage is covered by its marker (`Signoff.high_voltage_wells`,
      from the PDK's sign-off file), each net's voltage at the DC states and
      over the activities' periods at the supply that the PDK's rule
      states, from the electromigration check's pool, and the marker as the
      layout action drew it; but for the nets that
      `known_violations` lists for `high_voltage_wells`, or, where its
      target's `unchecked` names `electromigration`, whose
      opt-out it follows, that it is unchecked (see
      ledare/signoff/high_voltage_wells/high_voltage_wells.rs). It reads the
      HighVoltageWellsReport of `name_<pdk>_high_voltage_wells_report`, which
      its own program writes
      (ledare/signoff/high_voltage_wells/high_voltage_wells_report.rs), from
      the layout's cells too.
    * `name_<pdk>_poly_currents`: a test that each run of poly's current per
      um of its width is within the PDK's figure (`Signoff.poly_currents`,
      from the PDK's sign-off file), at each DC state that the spec
      declares, at every condition of the electromigration check's pool,
      poly meshed in each net's network of the layout's cells; but for the
      nets that `known_violations` lists for `poly_currents`, or, where its
      target's `unchecked` names `electromigration`, whose
      opt-out it follows, that it is unchecked (see
      ledare/signoff/poly_currents/poly_currents.py). It reads the
      PolyCurrentsReport of `name_<pdk>_poly_currents_report`, which its
      own program writes (`name_<pdk>_poly_currents_tool`).
    * `name_<pdk>_narrow_poly`: the same test of each run of poly whose DC
      drop is critical against a width below which it is narrow, a
      guideline (`Signoff.narrow_poly`, GF180MCU's 5.3 item 4, at Ledare's
      estimates of the width and the drop), for the nets that
      `known_violations` lists for `narrow_poly`, with what the block takes
      of the estimates. It reads
      the PolyCurrentsReport of `name_<pdk>_narrow_poly_report`, which its
      own program writes (`name_<pdk>_narrow_poly_tool`).
    * `name_<pdk>_hot_carriers`: a test of each MOSFET at its class's least
      length, a guideline (`Signoff.hot_carriers`, GF180MCU's 14.1.4.1 a, e
      and b, at Ledare's estimates of a fraction of the class's most V_DS
      and of a current through a channel): one that the DC states or the
      activities give a current through its channel at a |V_DS| above the
      fraction, an NMOS that conducts so each way, and a device that the
      block states aging-critical (`AgingCritical`) that conducts so, from
      the electromigration check's pool at the DC states and, over the
      activities, from a pool of its own,
      `name_<pdk>_hot_carriers_simulations`, of each channel's static drain
      current; but for the shortfalls that `known_violations` lists for
      `hot_carriers`, with what the block takes of the estimates, or, where
      its target's `unchecked` names `electromigration`, whose
      opt-out it follows, that it is unchecked (see
      ledare/signoff/hot_carriers/hot_carriers.rs). It reads the
      HotCarriersReport of `name_<pdk>_hot_carriers_report`, which its own
      program writes (ledare/signoff/hot_carriers/hot_carriers_report.rs).
    * `name_<pdk>_diode_bias`: a test that each diode, at every level of the
      block's hierarchy, is reverse-biased, a rule that no block declines
      (`Signoff.diode_bias`, SkyWater's AntennaDiode, GF180MCU's ANT.16):
      its anode at most the forward bias that the voltage check allows its
      junction above its cathode, the PDK's figure or Ledare's estimate,
      which the block may override with its own, at the DC states and over
      the activities' periods, from the electromigration check's pool; or,
      where its target's `unchecked` names `electromigration`, whose
      opt-out it follows, that it is unchecked (see
      ledare/signoff/diode_bias/diode_bias.rs). A block without a diode
      passes it. It reads the DiodeBiasReport of
      `name_<pdk>_diode_bias_report`, which its own program writes
      (ledare/signoff/diode_bias/diode_bias_report.rs).
    * `name_<pdk>_postlayout`: the spec test, with the extracted netlist as the
      block under test. If the layout doesn't pass LVS, it fails to build,
      without simulating: its planning and reports fail, naming the LVS
      test (decisions/signoff.md, "A generated layout that fails LVS
      fails the build"). Its simulations
      (`name_<pdk>_postlayout_simulations`) and reports
      (`name_<pdk>_postlayout_report`) are built as `name_<pdk>`'s are. It
      passes when exactly the expectations that the block lists for
      `postlayout` on the PDK fall short, which its arguments
      (`name_<pdk>_postlayout_arguments`) give it, with the reports, from
      the LedareBlockInfo of `name`; it is never tagged manual, so that
      the block's other requirements stay checked.
    * `name_<pdk>_render`: the layout rendered as an image, `name_<pdk>.png`,
      to look at. Tagged "manual": `bazel build` it by name. See "Looking at
      a layout" in docs/writing_a_block.md.
    * `name_<pdk>_gds_view`: a Mask-only page that shows the filled GDS,
      `name_<pdk>_gds_view.html` (the view alone, for a page that holds it, in
      its `fragment` output group), with KLayout `.lyp` layer groups plus
      Devices and Nets highlighting from the block's cells and circuit, to pan
      and zoom in a browser. Tagged "manual", as the render is.
    * `name_<pdk>_view`: an interactive layout viewer page,
      `name_<pdk>_view.html` (with the view alone in its `fragment` output
      group and a plain-text summary in its `summary` output group), showing
      Logical, Proportional, and Mask modes together with statements, nets,
      devices, and lowering choices on stick-diagram and procedural-layout
      blocks (falling back to Mask-only with Devices and Nets on blocks without
      routing IR). Tagged "manual".
    * `name_<pdk>_gds`: the layout, for use outside the package, and its
      cells (LedareCellsInfo), which the layout actions of the blocks that
      name it as a child place. The targets above are private to the
      package, so this is the only way to use the layout elsewhere. If the
      block is unfinished on the PDK, building it fails, printing the
      entries, and if it has no spec, saying so.

    and once, for all PDKs:

    * `name_cells`: the cells of `name_<pdk>_gds` on each of its PDKs,
      none without a layout, which the `name` of a block that names it as
      a child depends on. Manual.

    * `name_layout_golden` (only when `layout_golden` is set): a test that
      what the layout draws from the parameters on each PDK has the hashes
      in `layout_golden`, and that the transistors' fingers recognised in
      each layout are the schematic's (see ledare/layout/fingers.py);
      `bazel run` it with `-- --update` to write the file (which leaves a
      failure for fingers as it is). It draws nothing: it reads the
      Drawing, cells and circuit that `name_<pdk>_layout` wrote on each
      PDK. A rule writes its arguments (`name_layout_golden_arguments`)
      from the LedareBlockInfo of `name` and the layouts'
      LedareLayoutInfo. See `layout_golden_test`, and "Changing what
      layout code draws" in docs/layout.md.

    Args:
      name: Name of the block.
      srcs: The block's own Python helper files, if any; none, the default,
        for a block with no Python of its own. Each file is in one block's
        `srcs`.
      schematic: The block's schematic file label (in this package or another
        package's exported file), told by its extension: a drawn schematic,
        `<block>.schi`, which a Rust front end reads
        (docs/schematic_format.md), or a script, `<block>.schi.star`, which a
        Rust host evaluates (docs/schematic_scripts.md), in a build action
        with no Python of the block's; a bare `.star` is refused, as a script
        names its dialect. Its basename without its extension is a module's
        name, which no file of `srcs` has: the build writes `<stem>.py` in
        this package, whose generator, `<stem>:<stem>`, is the block's for the
        Python that imports one. Its `children` are what the file's `child()`
        reads. A later block of the package that names the same file shares
        the module, and states the first's `parameters_type` and `children`,
        or its BUILD file fails to load (`shared_module_problems` in
        script.bzl).
      parameters_type: The full name of the block's parameters message, e.g.
        "blocks.cdac.CdacParameters" (or `"ledare.NoParameters"`).
      spec: The block's bench and spec, data, `spec_of_data(...)`
        (docs/bench_format.md), whose checks the runner plans and reports
        (ledare/spec/runner), and which every program that reads the spec
        imports as a spec's class (`name_data_spec` and
        `name_hooks_spec`); a Python spec's class, "module:Class", is
        refused, as benches and specs are data only (decisions/specs.md,
        "A block's bench and spec are data, ..."); or None for a block
        without one, as
        work before a spec: it then has the checks that need no spec, not
        the spec checks, before or after layout, requirements or a sweep;
        and `name` fails to build, saying so, so that nothing uses a block
        that nothing can judge, as for an unfinished block.
      layout: The block's stick diagram, `<block>.stk` in this package, or
        its procedural layout, a Starlark script, `<block>.stk.star` in
        this package, told apart by the extension (a bare `.star` is
        refused, as a script names its dialect), from which the
        framework's build actions draw its layout, no Python of the
        block's, or None (docs/layout.md, "Drawing a block from its stick
        diagram"; docs/procedural_layouts.md). A diagram or a script
        places its `children` in rows of cells, as the cells that their own
        layouts drew. Of a diagram, on each process
        `name_<pdk>_stick` holds what each action wrote, the rows'
        declarations, the rows placed and the expansion, as text too; the
        block states its single cuts in the diagram, not in its parameters,
        which its layout refuses, and their reasons in its
        `guideline_declines`' `redundant_cuts`, which its sign-off table
        gives; and it makes `name_stick_edit`, a track edit on the diagram
        (below). Of a script, on each process `name_<pdk>_layout_script`
        holds what the host's action wrote, and the block states its single
        cuts in its parameters, with their reasons. Either makes `name_parameters_descriptors`, the descriptor
        set of the protos of the block's code, which types the diagram's
        formulas and reads the script's parameters.
      layout_edit: For one of Ledare's fixtures alone, under //ledare/tests,
        whose layout is its stick diagram: a `ledare_layout_edit` of the
        fixture's own, a label, a `testonly` program that edits what its
        layout actions drew before the fill and every check read it, or
        None (decisions/blocks.md, "One of Ledare's fixtures, under
        //ledare/tests, may edit what its stick diagram drew, ..."): it adds the shapes that break a rule on
        purpose and that no diagram draws, as a known failure's. The layout
        action runs it as `--pdk=<pdk> --parameters-file=<txtpb>
        --pdk-descriptor=<binpb> --cells-in=<binpb> --gds-in=<gds>
        --drawing-in=<binpb> --cells=<binpb> --gds=<gds> --drawing=<binpb>`,
        and it writes the cells, the drawn GDS and the golden's Drawing
        again, alike. Its `name` fails to build in a package of another
        block, and Bazel refuses it to a block that isn't `testonly`; a
        tool that draws the block in its process, and a sweep that checks
        a layout, refuse it, naming its layout's targets, as they would
        draw another layout.
      exceptions: Label of the target's exceptions textproto file in the
        package (e.g. `"inverter_exceptions.txtpb"`), a `ledare.Exceptions`
        message (`ledare/exceptions.proto`) holding its `known_violation`,
        `guideline_decline`, `unchecked`, and `transient_figure` entries,
        where the target alone reads it; or, where several targets read one
        file, the label of the `ledare_exceptions` target that names them
        (e.g. `":strongarm_shared_exceptions"`), told apart by the extension.
        Checked and extracted per check and process by
        `name_exceptions_extract` (`//ledare/exceptions:exceptions_extract`).
        See `CHECKS` in `ledare/listing.bzl` and `ledare/exceptions/`.
      unfinished: Processes on which the target's `exceptions` file lists a
        shortfall that a foundry or its use rejects (`drc`, a hazard that a
        deck answers, `tap_distance`, `device_sizes` or `postlayout`),
        marking the target unfinished there so `name` and `name_<pdk>_gds`
        fail to build; held equal to the file's entries by
        `name_exceptions_extract`.
        Only with `exceptions`.
      unsimulated: Dict from a kind of simulation that the block's spec
        checks leave out, `monte_carlo` or `gradients` (`UNSIMULATED` in
        ledare/listing.bzl), to why, the same on every PDK, which mustn't
        be blank or break a line: the checks, before layout and after it,
        neither plan nor run the spec's tests that declare a measurement
        of that kind (a `monte_carlo(...)` population, `gradients(...)`),
        getting the kinds alone, and the sign-off table rates the spec
        Unchecked, and the qualification table, with the reasons, says so.
        Only of a block with a spec; the planning fails where the spec has
        no test of a kind that it names, or where it leaves no test. It
        marks the block unfinished, as nothing has judged its statistics:
        `name` and `name_<pdk>_gds` fail to build, saying so
        (decisions/specs.md, "A target may leave its spec's tests of Monte
        Carlo samples ...").
      declined_estimates: Dict from an estimate of Ledare's of what a PDK
        doesn't publish (`ESTIMATES` in ledare/listing.bzl, as
        "estimated_resistor_mismatch") to why the block declines it, the
        same on every process that has it, which mustn't be blank or break
        a line: its checks hold it to none of the estimate, as its spec
        checks' Monte Carlo samples leave a mismatch's units at their
        nominal values, which they get the name of alone, and its results
        say so, with the reason. It fails to load on an estimate that none
        of the block's processes has, a mismatch's in a block without a
        spec, and one that `estimate_overrides` names too; and the spec
        test fails where nothing in the block rests on it, as the reports
        record it (proposals/done/estimates.md, "4. How to override or opt
        out").
      estimate_overrides: Dict from PDK name to a dict from an estimate of
        Ledare's to the block's own figure in its place there, a dict of
        `value`, a number above 0 in the estimate's unit (`ESTIMATES`), and
        `why`, such as `{"gf180mcuD": {"estimated_resistor_mismatch":
        {"value": 2.5, "why": "..."}}}`: its spec checks' samples deal a
        mismatch by the block's figure, which they get the value of alone,
        and its results say so, with the reason. It fails to load on an
        estimate that the process doesn't have, and as
        `declined_estimates` does; and the spec test fails where nothing in
        the block rests on it there, or where it gives the estimate's own
        figure.
      parameters_files: Dict from PDK name (e.g. "sky130A") to the textproto
        with the block's parameters for that PDK. The block's PDKs are the
        keys of this and of `parameters`, each one of `PDKS` in
        ledare/pdk/pdks.bzl, as are the keys of `requirements_files` and
        `requirements`; another fails when the BUILD file loads.
      requirements_files: Dict from PDK name to the textproto with what the
        block's use requires on that PDK, the conditions and limits that its
        spec reads as `self.requirements`: a message of the type that the
        spec declares (`Spec[InverterParameters, InverterRequirements]`).
        Its keys and those of `requirements` are the block's PDKs. A field
        that the message doesn't have, a required one that the file and
        `requirements` leave out, or a unit without its value, fails the
        build, naming the block and the PDK. Both are empty (the default)
        for a block whose spec declares `NoRequirements`, which requires
        nothing, as Ledare's fixtures' specs do.
      parameters: Dict from PDK name to a dict of parameters that the block
        states inline on that PDK, such as `{"gf180mcuD": {"w": {"um":
        3.6}}, "sky130A": {...}}`, a dict per PDK. Each is merged over the
        PDK's file of `parameters_files`, or is the block's parameters there
        if it has none. The parameters message's descriptor maps it
        (`parameters.with_values`): a key names a field, a dict sets a
        message (`{"um": 3.6}` a `Length`), a list a repeated field, and a
        string an enum by its value's name. A key replaces the file's value,
        a list too, and a dict is merged field by field.
        `name_<pdk>_parameters` gets the dict as `json.encode` on its
        command line, an action's argument, not a file format, and fails,
        naming the block, the PDK and the field's path, on a misspelled or
        ill-typed field.
      requirements: Dict from PDK name to a dict of requirements that the
        block states inline on that PDK, merged over its file of
        `requirements_files` as `parameters` is, and checked as the file is.
      children: Dict from a field of the block's parameters message, a
        message of another block's parameters, to the target of the block
        that it places with them, its `name`, e.g. `{"comparator":
        "//blocks/strongarm"}`: the block's children. The build fills in
        each field, on each PDK, from the child's built parameters there
        (`name_<pdk>_parameters`), so the block's parameter files and
        `parameters` don't state it, and fails if they do; a block whose
        children's are all its parameters states `{}` on each of its PDKs
        in `parameters`, and each child must have parameters on each of
        them. The children are among the block's dependencies, so one that
        is unfinished fails `name`, with its reason, and in
        its LedareBlockInfo, and the children test (`name_<pdk>_children`)
        checks that the schematic and the benches place other blocks'
        modules only so. A block with a layout places its children's cells,
        those that their own layout actions drew, which its layout action
        reads (from each child's `name_<pdk>_gds`, through its `name_cells`,
        which `name` depends on)
        and never draws, so each child must have a layout too, or the
        block's parameters fail to build, naming it. A field is one
        message: a repeated field or a map can't be named by one target.
      deps: Further dependencies, e.g. the proto library of the block's
        parameters, and other blocks whose code its own uses, by their
        `name_schematic` (`_schematic_of`).
      size: Size of the layout's golden test (default small), when
        `layout_golden` is set; it reads the layout that its layout action
        drew rather than drawing it. The block's other tests, such as its
        children and purity tests, stay small, and so do its spec tests
        and its layout's checks, which only read their reports, whose
        actions have no deadline of their own. A variant (`ledare_variant`)
        doesn't inherit it.
      shard_count: Shards of each spec check (default 1), each a build
        action on one CPU, with no deadline of its own (a command's outer
        timeout stops one that hangs; decisions/netlists_and_simulation.md,
        "A simulation pool's actions and a spec check's report actions have
        no deadline of their own"), among
        which the methods at their conditions are dealt.
      simulations: simulation_schedule(...) options for the shared pool:
        maximum stage depth, each stage planned in one action. Solver
        sessions are deduplicated before check sharding; every solve uses
        one CPU.
      visibility: Visibility of `name`, the block.
      layout_golden: Optional golden file path within the package (e.g.
        `name_layout_golden.txtpb`, or in a subdirectory) to pin layout
        hashes with `name_layout_golden`. Omit (`None`) to skip generating
        a layout golden test. Only with a `layout`.
      golden_spdx: Optional label of a `golden_spdx_header` target whose
        notice is written into the layout golden. Only with `layout_golden`.
      subcell_depth: The levels of subcells that the block's stick diagram
        or procedural layout may nest (stick_format.md and
        procedural_layouts.md, "Subcells"), each a `def` of the diagram
        that a row of cells calls, or a function of the script's top level
        that a row of cells places: 1, the default, where a subcell calls
        none, 2 where one does, and so on: a subcell of level k + 1 is one
        that a subcell of level k calls. The build declares the chains of
        that many levels on each process, a variant's as its block's, which
        shares it, and the front end or the host's plan refuses a call
        deeper, naming the depth that it needs; only with a stick diagram's
        or a procedural layout's `layout`.
    """
    of_processes = processes_of(name, {
        "parameters": parameters,
        "parameters_files": parameters_files,
        "requirements": requirements,
        "requirements_files": requirements_files,
    })
    if of_processes.problem:
        fail(of_processes.problem)
    processes = of_processes.processes
    problem = children_problem(name, children)
    if problem:
        fail(problem)

    # Its schematic file: its generator is the module that the build writes
    # from it, `<stem>.py`, which holds it as `<stem>`, by the file's target,
    # `<stem>_schematic_module`, which a later block of the package that
    # names the file finds and shares (`shared_module_problems`).
    schematic_label = native.package_relative_label(schematic) if schematic and type(schematic) in ("string", "Label") else None
    problems = schematic_problems(name, schematic_label or schematic, parameters_type, srcs)
    if problems:
        fail("\n".join(problems))
    package = native.package_name()
    stem = schematic_stem(schematic_label)
    schematic_ref = schematic_label.name if schematic_label.repo_name == "" and schematic_label.package == package else (str(schematic_label) if schematic_label.repo_name else "//%s:%s" % (schematic_label.package, schematic_label.name))
    found = native.existing_rule(stem + "_schematic_module")
    found_script = None
    if found and found.get("script"):
        found_label = native.package_relative_label(found["script"])
        found_script = found_label.name if found_label.repo_name == "" and found_label.package == package else (str(found_label) if found_label.repo_name else "//%s:%s" % (found_label.package, found_label.name))
    problems = shared_module_problems(name, schematic_ref, parameters_type, _label_texts(children), struct(
        name = found["name"],
        kind = found["kind"],
        first = found.get("generator_name") or found["name"],
        script = found_script,
        parameters_type = found.get("parameters_type"),
        children = _label_texts(found.get("children") or {}),
    ) if found else None)
    if problems:
        fail("\n".join(problems))
    shared = bool(found)
    if not spec:
        if requirements_files or requirements:
            fail("requirements_files and requirements: %s has no spec, whose requirements message they would be" % name)

    # A spec of data, bundled in one file, which the runner's actions and
    # the sweep read, and its hooks, which every other program that imports
    # the spec's class imports by its reference: each an input of what reads
    # it alone, never of the block's code; and so the module that imports
    # them as a class and the gradients' that its checks are given
    # (`spec_of_data`), `name_spec_deps`, which the block's LedareBlockInfo
    # names for the programs that read the spec (`name_spec_libraries`).
    # A Python spec's class is refused.
    data = spec if type(spec) == "struct" else None
    spec_deps = []
    process = None
    if data:
        spec_data(name = name + "_data_spec", data = data, visibility = ["//visibility:private"])
        hooks_spec(name = name + "_hooks_spec", data = ":" + name + "_data_spec", visibility = ["//visibility:private"])
        spec_deps = [Label("//ledare/spec:data_spec")]
        if data.process:
            found = native.package_relative_label(data.process)
            process = (found.package + "/" + found.name).replace("/", ".")
            spec_deps.append(data.process)
    elif spec:
        fail("%s: spec = %s names a Python spec's class, but a block's bench and spec are data: give them as spec_of_data(bench = \"<block>.bench\", spec = \"<block>.spec\", ...) (docs/bench_format.md)" % (name, json.encode(spec)))

    # Its layout, a stick diagram or a procedural layout (`layout`), told
    # apart by its extension. Its BUILD file fails to load
    # where `layout` is neither a `.stk` nor a `.stk.star` file of its package
    # (`layout_problem` in ledare/layout_file.bzl). A schematic is a
    # `.schi` or a `.schi.star` file, so no layout is its schematic too.
    problem = layout_problem(name, layout)
    if problem:
        fail(problem)
    diagram = layout if layout and layout.endswith(".stk") else None
    layout_script = layout if layout and layout.endswith(".stk.star") else None
    has_layout = bool(layout)
    if layout_edit and not diagram:
        fail("%s: layout_edit = %s edits what its stick diagram drew, but its layout is no diagram: give it `layout = \"<block>.stk\"`" % (name, json.encode(layout_edit)))

    _check_exceptions(name, processes, exceptions, unfinished)
    check_unsimulated(name, unsimulated, spec = bool(spec))
    check_estimates(name, processes, declined_estimates, estimate_overrides, spec = bool(spec), layout = has_layout)
    golden_problem = layout_golden_problem(name, has_layout, layout_golden, golden_spdx)
    if golden_problem:
        fail(golden_problem)

    # The levels of a stick diagram's or a procedural layout's subcells,
    # which its layout targets' chains declare (`_block`, which refuses a
    # depth below 1).
    if subcell_depth != None and not diagram and not layout_script:
        fail("subcell_depth: %s's layout is no stick diagram or procedural layout, whose subcells it would bound: give it with `layout = \"<block>.stk\"` or `layout = \"<block>.stk.star\"` alone" % name)

    required = sorted({pdk: None for pdk in list(requirements_files) + list(requirements)})
    if required and required != sorted(processes):
        fail("requirements_files and requirements: %s has parameters on %s, but requirements on %s" % (
            name,
            ", ".join(sorted(processes)),
            ", ".join(required),
        ))

    library, library_visibility = _library(
        name,
        package,
        visibility,
        spec = bool(spec),
        unsimulated = unsimulated,
        unfinished = unfinished,
        exceptions = exceptions,
    )
    exceptions_extract = _facts_and_extraction(name, processes, has_layout, bool(spec), unfinished, exceptions)

    # The descriptor set of the protos of the block's code, its parameters
    # message's among them, which types its stick diagram's formulas and
    # its schematic file's reading of its parameters, as the build compiled
    # them, so that no block code runs to read them. Gathered from its `deps`
    # and children (plus `//ledare:parameters_py_pb2` when `parameters_type`
    # is `ledare.NoParameters`, since `_FRAMEWORK_DEPS` brings it into
    # `name_code` and forbids repeating it in `deps`), as its code holds the
    # generated module, which is written from the set.
    no_parameters_deps = [Label("//ledare:parameters_py_pb2")] if parameters_type == "ledare.NoParameters" else []
    _parameters_descriptors(
        name = name + "_parameters_descriptors",
        deps = _distinct(deps + list(children.values()) + no_parameters_deps),
        visibility = ["//visibility:private"],
    )

    # Each PDK's deterministic binary parameters (`.binpb`), which every
    # target of the block uses, and its tests and binaries read through
    # `name_parameters`.
    raw_parameters_files = {pdk: f for pdk, f in parameters_files.items() if f}
    code = ":" + name + "_code"
    parameters_files = _merged_parameters(
        name,
        package,
        processes,
        parameters_files,
        parameters,
        parameters_type,
        ":" + name + "_parameters_descriptors",
        children,
        has_layout,
        library_visibility,
    )

    # A schematic file's generator, for the Python that imports one: a
    # module of the file's name that the build writes in the package, which
    # the block's code holds in place of a generator of its own, with the
    # generator of a schematic file and the programs that it runs, its front
    # end's and the finish's (proposals/done/procedural_schematics.md, "The
    # generated module", "The switch"; proposals/done/schematic_format.md, "The
    # build"). The file's target, which the first block of the package that
    # names the file makes and a later one depends on, with a descriptor set
    # of its own, `<stem>_schematic_descriptors`, which reaches no block's
    # code of the package (`_module_descriptors_deps`).
    front_end = SCHEMATIC_KINDS[schematic_kind(schematic_label)].front_end
    if not shared:
        _parameters_descriptors(
            name = stem + "_schematic_descriptors",
            deps = _distinct(_module_descriptors_deps(deps) + no_parameters_deps),
            visibility = ["//visibility:private"],
        )
        generated_module(
            name = stem + "_schematic_module",
            children = children,
            descriptors = ":" + stem + "_schematic_descriptors",
            host = front_end,
            parameters_type = parameters_type,
            script = schematic_label,
            visibility = ["//visibility:private"],
        )
    script_srcs = [":" + stem + "_schematic_module"]
    script_deps = [Label("//ledare/schematic/procedural:script")]
    script_data = [
        FINISH,
        front_end,
    ]

    # The block's code, which `name` forwards, and which the binaries that
    # `name` names import: `name` depends on them, so they can't depend on
    # it. A parent's children are among its dependencies, so that an
    # unfinished one fails the parent's `name`, with its reason.
    py_library(
        name = name + "_code",
        srcs = sorted(srcs) + script_srcs,
        data = script_data,
        deps = _distinct(deps + list(children.values())) + _FRAMEWORK_DEPS + script_deps,
        # A block's code may name a PDK, which the pdk_names aspect reads in
        # Ledare's other Python (ledare/lint/pdk_names.bzl).
        tags = [BLOCK_CODE],
        visibility = ["//visibility:private"],
    )

    # And with its children's `name_schematic`, which `name_schematic`
    # forwards.
    py_library(
        name = name + "_schematic_code",
        srcs = srcs + script_srcs,
        data = script_data,
        deps = _distinct(deps + [_schematic_of(child) for child in children.values()]) + _FRAMEWORK_DEPS + script_deps,
        # Block code, as `name_code` is.
        tags = [BLOCK_CODE],
        visibility = ["//visibility:private"],
    )

    # Other packages use the block's code through `name`, not its files.
    # Schematic files keep Bazel's normal visibility (private unless the owning
    # package explicitly calls `exports_files`, and compatible with generated
    # `.schi`/`.schi.star` targets).
    native.exports_files(srcs + ([layout] if layout else []), visibility = ["//visibility:private"])

    # Of a spec of data, what imports it as a spec's class, apart from the
    # block's code, so that an edit of the format's crate, which the class's
    # extension links, reruns only the programs that read the spec
    # (decisions/specs.md, "A spec of data reaches only the actions that
    # read it, ..."): the block's LedareBlockInfo names it, and each check
    # that reads the spec depends on it (`name_spec_libraries`).
    if data:
        py_library(
            name = name + "_spec_deps",
            deps = spec_deps,
            visibility = ["//visibility:private"],
        )

    requirement_targets = _requirements(
        name,
        package,
        processes,
        requirements_files,
        requirements,
        ":" + name + "_data_spec",
        library_visibility,
    ) if spec else {}
    schedule = simulations or simulation_schedule()

    raw_requirements_files = {pdk: f for pdk, f in requirements_files.items() if f}

    # The block: its code, and what its checks are built from.
    _block(
        name = library,
        deps = [code],
        block = "//%s:%s" % (package, name),
        children = children,
        children_cells = _children_cells(children) if has_layout else [],
        children_circuits = _children_circuits(children),
        children_views = _children_views(children) if schematic_kind(schematic_label) == ".schi" else [],
        spec_data = ":" + name + "_data_spec" if data else None,
        spec_hooks = ":" + name + "_hooks_spec" if data else None,
        spec_libraries = ":" + name + "_spec_deps" if data else None,
        process_library = data.process if data and data.process else None,
        process = process or "",
        layout_edit = layout_edit,
        diagram = diagram,
        subcell_depth = subcell_depth if subcell_depth != None else 1,
        layout_script = layout_script,
        diagram_descriptors = ":" + name + "_parameters_descriptors" if layout else None,
        script = schematic_label,
        script_descriptors = ":" + name + "_parameters_descriptors",
        parameters_type = parameters_type,
        processes = processes,
        parameters_files = parameters_files,
        requirements_files = requirement_targets,
        raw_parameters_values = {pdk: json.encode(vals) for pdk, vals in parameters.items()},
        raw_requirements_values = {pdk: json.encode(vals) for pdk, vals in requirements.items()},
        exceptions = exceptions_extract,
        unsimulated = unsimulated,
        declined_estimates = declined_estimates,
        estimate_overrides = {pdk: json.encode(overrides) for pdk, overrides in estimate_overrides.items()},
        stages = schedule.stages,
        visibility = library_visibility,
    )
    _schematic(
        name = library + "_schematic",
        block = ":" + library,
        deps = [":" + name + "_schematic_code"],
        visibility = library_visibility,
    )

    # The libraries of its spec of data's measurement types, which its
    # sweep and its variants' run in their process, and none of its other
    # programs carries; a variant's are its block's.
    if spec:
        py_library(
            name = name + "_measurement_types",
            deps = [_library_of(found) for found in data.types] if data else [],
            visibility = visibility,
        )

    # Every check of the block, and its sweep, made from the block's target
    # and what is chosen here, when BUILD files load, as a variant's are made
    # in any package (`ledare_variant`).
    _block_checks(
        name = name,
        block = ":" + library,
        schematic = ":" + library + "_schematic",
        processes = processes,
        layout = has_layout,
        layout_files = ["%s/%s" % (package, layout)] if layout else [],
        spec = bool(spec),
        measurement_types = ":" + name + "_measurement_types" if spec else None,
        golden = layout_golden,
        golden_spdx = golden_spdx,
        size = size,
        shard_count = shard_count,
        unfinished = unfinished,
        exceptions = exceptions,
        visibility = library_visibility,
        cells_visibility = visibility,
        unsimulated = unsimulated,
        declined_estimates = declined_estimates,
        estimate_overrides = estimate_overrides,
        drawn_schematic = schematic_kind(schematic_label) == ".schi",
        raw_parameters_files = raw_parameters_files,
        raw_requirements_files = raw_requirements_files,
    )

    # The circuit that the block's generator builds from its parameters,
    # which the Python that runs its generator builds in its process, is
    # the one that its actions wrote, on each of its processes, both read
    # through its description; a block that shares the file has its own, at
    # its own parameters. A variant runs the same programs on the same
    # file, so has none of its own.
    _check_test(
        "generated_module",
        name = name + "_generated_module_test",
        size = "small",
        main_module = "ledare.schematic.procedural.generator_circuits",
        args = ["--block=//%s:%s" % (package, name)] + [
            "--circuit=%s=$(rlocationpath :%s_%s_schematic_circuit.binpb)" % (pdk, name, pdk)
            for pdk in processes
        ],
        data = [":%s_%s_schematic_circuit.binpb" % (name, pdk) for pdk in processes],
        deps = [
            ":" + name + "_description",
            Label("//ledare/schematic/procedural:generator_circuits"),
        ] + [Label("//ledare/pdk:" + pdk + "_descriptor") for pdk in processes],
    )

    # The block's own sources have no side effects.
    _check_test(
        "purity",
        name = name + "_purity",
        size = "small",
        main_module = "ledare.lint.purity",
        args = ["$(rootpaths " + src + ")" for src in srcs],
        data = srcs,
        deps = [Label("//ledare/lint:purity")],
    )

    # A track edit on its stick diagram, checked against the block's own
    # parameters on each of its processes; each variant's build checks its
    # own, as it draws from the edited diagram.
    if diagram:
        stick_edit = Label("//ledare/layout/stick/frontend:stick_edit")
        pdk_descriptors = Label("//ledare/layout/stick/frontend:pdk_descriptors")
        files = {
            pdk: struct(
                parameters = ":%s_%s_parameters.binpb" % (name, pdk),
                circuit = ":%s_%s_schematic_circuit.binpb" % (name, pdk),
                images = ":%s_%s_net_images.binpb" % (name, pdk),
                descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
            )
            for pdk in processes
        }
        py_binary(
            python_version = PYTHON_VERSION,
            name = name + "_stick_edit",
            main_module = "ledare.layout.stick.edit",
            args = [
                "--source=%s/%s" % (package, layout),
                "--stick-edit=$(rlocationpath %s)" % stick_edit,
                "--descriptors=$(rlocationpath :%s_parameters_descriptors)" % name,
                "--message=" + parameters_type,
                "--pdks=" + ",".join(processes),
                "--pdk-descriptors=$(rlocationpath %s)" % pdk_descriptors,
            ] + [
                "--variant=%s:%s:%s" % (name, pdk, ":".join([
                    "$(rlocationpath %s)" % f
                    for f in (found.parameters, found.circuit, found.images, found.descriptor)
                ]))
                for pdk, found in files.items()
            ],
            data = [
                ":%s_parameters_descriptors" % name,
                pdk_descriptors,
                stick_edit,
            ] + [
                f
                for found in files.values()
                for f in (found.parameters, found.circuit, found.images, found.descriptor)
            ],
            deps = [Label("//ledare/layout/stick:edit")],
        )

def ledare_variant(
        name,
        block,
        parameters_files = {},
        requirements_files = {},
        parameters = {},
        requirements = {},
        has_layout = True,
        exceptions = None,
        unfinished = [],
        unsimulated = {},
        declined_estimates = {},
        estimate_overrides = {},
        size = "small",
        shard_count = 1,
        simulations = None,
        visibility = None,
        layout_golden = None,
        golden_spdx = None):
    """A declared parameter set of a block, and every check of the block at it.

    A variant is the block at other parameters, or for a use with other
    requirements: the buffer's second stage, three times the inverter, is
    `ledare_variant(name = "inverter_x3", block = "//blocks/inverter",
    ...)` in the buffer's package. It has the block's code, schematic,
    spec and layout, if the block has one, which it reads from
    the block's LedareBlockInfo, and parameters and requirements of its
    own, which merge over the block's on each process: the block's built
    file first, then the variant's file, then its dict, as `parameters`
    merges over a file in `ledare_block`. In the package of the block
    whose parameters message it is (its `owner`, also for a variant of a
    variant), a variant may set any parameter; elsewhere, only the fields
    that the block exposes, `[(ledare.variant) = true]` on the fields of
    its parameters message, which the build checks. It may change any
    requirement, and set none of the fields that the block's children fill
    in, which the build fills in from the block's children.

    Its targets are its block's, with the same names, made from the
    variant's `name` as `ledare_block` makes a block's from its own
    (`name`, `name_<pdk>`, `name_<pdk>_parameters`,
    `name_<pdk>_parameters_binary`, `name_<pdk>_parameters_file_binary`,
    `name_<pdk>_schematic_circuit`, `name_<pdk>_requirements`,
    `name_<pdk>_requirements_binary`, `name_<pdk>_requirements_file_binary`,
    `name_parameters`, `name_<pdk>_children`,
    `name_signoff_table`, `name_<pdk>_signoff_data`, `name_<pdk>_signoff_view`,
    `name_<pdk>_info_view` and
    `name_qualification_table`, which render its tables and interactive views,
    and `name_sweep`, with `name_measurement_types`, its block's, and
    for a block with a layout, the layout's and its
    checks, the spec after layout, `name_<pdk>_gds` and, when
    `layout_golden` is set, `name_layout_golden`; see `ledare_block`), but none of a block's code:
    no `name_code`, binaries or purity test. Which they are is chosen when
    BUILD files load, and a variant's can't read its block's, so a variant
    of a block without a layout states `has_layout = False`; its parameters
    and requirements, which every target of it reads, fail to build, naming
    the block and the fix, if that disagrees with the block. So adding a
    layout to a block, or removing one, breaks each variant of it that
    doesn't say so, in every package, until it does.

    * `name` is a rule that forwards the block's target, so that what
      depends on the variant imports the block's code, and returns
      LedareBlockInfo, with the block's code's entry points and binaries,
      its children, and the variant's own files and listings. If the
      variant is unfinished, listing on any PDK a shortfall that marks it
      so (see `ledare_block`'s `exceptions` and `unfinished`), or leaving its
      spec's Monte Carlo or gradients unsimulated (`unsimulated`), `name`
      instead fails to build, giving the reason, and the variant is
      `name_library`, which only its own package, scratch code and
      framework_tests can use.
      A variant of a block that is unfinished, or has no spec, fails to
      build, as the block's `name` does.
    * `name_schematic` forwards the block's `name_schematic`, its code
      without its layout's, with the variant's LedareBlockInfo, as a
      block's does (`name_library_schematic` where `name` is
      `name_library`).
    * `name_<pdk>_parameters` and `name_<pdk>_requirements`, for each of
      its processes, are its deterministic binary parameters and requirements
      there (`.binpb`), built by `//ledare/params:merge_parameters` from the
      block's built `.binpb` files and the variant's Stage-1 compiled raw
      files and inline values (`name_<pdk>_parameters_binary` and
      `name_<pdk>_requirements_binary` alias them); and
      `name_<pdk>_schematic_circuit` by its schematic file's front end and
      finish actions, from the variant's parameters.

    Args:
      name: Name of the variant: what it is, such as `inverter_x3` or
        `current_mirror_ratio1`.
      block: The block's target, its `name`, e.g. "//blocks/inverter".
      parameters_files: Dict from PDK name to a textproto that the
        variant's parameters merge over the block's there, as a sweep's
        variant merges (a scalar or a repeated field that it sets replaces
        the block's, and a message merges field by field), so that its
        `pins: []` sets nothing and leaves the block's values, where the
        dict's `{"pins": []}` empties them. The variant's
        processes are the keys of this, `parameters`, `requirements_files`
        and `requirements`, each one of the block's; `{}` keeps a process
        as the block has it.
      requirements_files: Dict from PDK name to a textproto that merges
        over the block's requirements there, as `parameters_files` over its
        parameters.
      parameters: Dict from PDK name to a dict of parameters that merge
        over the block's and the file's there, as `ledare_block`'s
        `parameters` merge over its file, e.g. `{"sky130A": {"wn": {"um":
        2.52}}}`.
      requirements: Dict from PDK name to a dict of requirements that merge
        over the block's and the file's there, as `parameters`.
      has_layout: Whether the block has a layout, as its `layout` says:
        True, the default, for one that has, whose layout the variant
        draws and checks; False for one with only a schematic, a bench and
        a spec, whose variant has only the targets before layout, as the
        block has, and takes no `layout_golden`, nor a listing of a check
        of a layout, which are of a layout.
      unsimulated: As `ledare_block`'s, for the variant: not the block's,
        as each target chooses what its checks leave out.
      declined_estimates: As `ledare_block`'s, for the variant: not the
        block's, as the reason is about the variant's sizes and use.
      estimate_overrides: As `ledare_block`'s, for the variant: not the
        block's.
      size: Size of the variant's layout's golden test (default small), when
        `layout_golden` is set, as `ledare_block`'s `size` says. It isn't
        inherited from the block: a variant of a block that needs another
        states it too.
      shard_count: Shards of each spec check (default 1), as
        `ledare_block`'s `shard_count` says.
      simulations: simulation_schedule(...) options for the spec checks'
        pools, or None for the block's. Stated, they replace the block's
        whole schedule: what they leave out is Ledare's default, not the
        block's.
      visibility: Visibility of `name`, the variant.
      layout_golden: Optional golden file path within the package (e.g.
        `name_layout_golden.txtpb`, or in a subdirectory) to pin layout
        hashes with `name_layout_golden`. Omit (`None`) to skip generating
        a layout golden test. Not with `has_layout = False`.
      golden_spdx: Optional label of a `golden_spdx_header` target whose
        notice is written into this variant's layout golden. Only with
        `layout_golden`.
      exceptions: As `ledare_block`'s, for the variant; where it shares its
        block's file, a `ledare_exceptions` target that names both, and the
        file names both targets.
      unfinished: As `ledare_block`'s, for the variant: processes on which
        its `exceptions` file lists what marks it unfinished. Only with
        `exceptions`.
    """
    if type(block) != "string":
        fail("block: %s's block is a %s, not the label of a block's target" % (name, type(block)))
    if type(has_layout) != "bool":
        fail("has_layout: %s's has_layout is a %s, not whether its block has a layout, True or False" % (name, type(has_layout)))
    of_processes = processes_of(name, {
        "parameters": parameters,
        "parameters_files": parameters_files,
        "requirements": requirements,
        "requirements_files": requirements_files,
    }, variant = True)
    if of_processes.problem:
        fail(of_processes.problem)
    processes = of_processes.processes
    _check_exceptions(name, processes, exceptions, unfinished)
    check_unsimulated(name, unsimulated)
    check_estimates(name, processes, declined_estimates, estimate_overrides, layout = has_layout)
    golden_problem = layout_golden_problem(name, has_layout, layout_golden, golden_spdx, variant = True)
    if golden_problem:
        fail(golden_problem)
    package = native.package_name()
    library, library_visibility = _library(
        name,
        package,
        visibility,
        unsimulated = unsimulated,
        unfinished = unfinished,
        exceptions = exceptions,
    )
    exceptions_extract = _facts_and_extraction(name, processes, has_layout, True, unfinished, exceptions)

    # Its parameters and requirements on each process, over its block's,
    # which its checks read, and its tests and binaries through
    # `name_parameters`.
    built = {"parameters": {}, "requirements": {}}
    raw_parameters_files = {pdk: f for pdk, f in parameters_files.items() if f}
    raw_requirements_files = {pdk: f for pdk, f in requirements_files.items() if f}
    for pdk in processes:
        source = "//%s:%s on %s" % (package, name, pdk)
        param_file_bin = None
        if pdk in raw_parameters_files:
            param_file_bin = name + "_" + pdk + "_parameters_file_binary"
            _block_proto_binary(
                name = param_file_bin,
                allow_extensions = True,
                allow_partial = True,
                block = block,
                kind = "parameters",
                layoutless = not has_layout,
                out = name + "_" + pdk + "_parameters_file.binpb",
                pdk = pdk,
                source = source,
                src = raw_parameters_files[pdk],
                visibility = library_visibility,
            )
            param_file_bin = ":" + param_file_bin
        target = name + "_" + pdk + "_parameters"
        _block_parameters(
            name = target,
            out = target + ".binpb",
            block = block,
            pdk = pdk,
            file_binary = param_file_bin,
            layoutless = not has_layout,
            values = json.encode(parameters.get(pdk, {})),
            source = source,
        )
        built["parameters"][pdk] = ":" + target

        req_file_bin = None
        if pdk in raw_requirements_files:
            req_file_bin = name + "_" + pdk + "_requirements_file_binary"
            _block_proto_binary(
                name = req_file_bin,
                allow_extensions = True,
                allow_partial = True,
                block = block,
                kind = "requirements",
                layoutless = not has_layout,
                out = name + "_" + pdk + "_requirements_file.binpb",
                pdk = pdk,
                source = source,
                src = raw_requirements_files[pdk],
                visibility = library_visibility,
            )
            req_file_bin = ":" + req_file_bin
        target = name + "_" + pdk + "_requirements"
        _block_requirements(
            name = target,
            out = target + ".binpb",
            block = block,
            pdk = pdk,
            file_binary = req_file_bin,
            layoutless = not has_layout,
            values = json.encode(requirements[pdk]) if pdk in requirements else "",
            source = source,
        )
        built["requirements"][pdk] = ":" + target
    schedule = simulations or struct(stages = 0)

    # The variant: its block's code, and what its checks are built from.
    _block(
        name = library,
        deps = [block],
        block = "//%s:%s" % (package, name),
        processes = processes,
        parameters_files = built["parameters"],
        requirements_files = built["requirements"],
        raw_parameters_values = {pdk: json.encode(vals) for pdk, vals in parameters.items()},
        raw_requirements_values = {pdk: json.encode(vals) for pdk, vals in requirements.items()},
        exceptions = exceptions_extract,
        unsimulated = unsimulated,
        declined_estimates = declined_estimates,
        estimate_overrides = {pdk: json.encode(overrides) for pdk, overrides in estimate_overrides.items()},
        stages = schedule.stages,
        visibility = library_visibility,
    )
    _schematic(
        name = library + "_schematic",
        block = ":" + library,
        deps = [_schematic_of(block)],
        visibility = library_visibility,
    )

    # Its block's measurement types, for a variant of it.
    py_library(
        name = name + "_measurement_types",
        deps = [_measurement_types_of(block)],
        visibility = visibility,
    )

    # Every check of its block, as a block's are made.
    _block_checks(
        name = name,
        block = ":" + library,
        schematic = ":" + library + "_schematic",
        processes = processes,
        layout = has_layout,
        measurement_types = ":" + name + "_measurement_types",
        golden = layout_golden,
        golden_spdx = golden_spdx,
        size = size,
        shard_count = shard_count,
        unfinished = unfinished,
        exceptions = exceptions,
        visibility = library_visibility,
        cells_visibility = visibility,
        unsimulated = unsimulated,
        declined_estimates = declined_estimates,
        estimate_overrides = estimate_overrides,
        raw_parameters_files = raw_parameters_files,
        raw_requirements_files = raw_requirements_files,
    )

def _requirements(name, package, processes, requirements_files, requirements, spec_data_target, file_binary_visibility):
    """Builds the deterministic binary requirement files (`.binpb`) by PDK.

    Stage 1 compiles each PDK's raw file of `requirements_files` (if any) via
    `_block_proto_binary` (`name_<pdk>_requirements_file_binary`), and Stage 2
    merges inline `requirements` and checks required fields, bounds, and
    quantities via `//ledare/params:merge_parameters --kind=requirements`,
    writing `name_<pdk>_requirements.binpb`. A block without either builds
    from none, which checks that its spec's requirements message has no
    required fields (such as `NoRequirements`).
    """
    built = {}
    for pdk in processes:
        file = requirements_files.get(pdk)
        file_bin = None
        if file:
            file_bin = name + "_" + pdk + "_requirements_file_binary"
            _block_proto_binary(
                name = file_bin,
                allow_extensions = True,
                allow_partial = True,
                kind = "requirements",
                out = name + "_" + pdk + "_requirements_file.binpb",
                spec_data = spec_data_target,
                src = file,
                visibility = file_binary_visibility,
            )
            file_bin = ":" + file_bin
        target = name + "_" + pdk + "_requirements"
        _block_requirements(
            name = target,
            out = target + ".binpb",
            file_binary = file_bin,
            pdk = pdk,
            source = "//%s:%s on %s" % (package, name, pdk),
            spec_data = spec_data_target,
            values = json.encode(requirements[pdk]) if pdk in requirements else "",
        )
        built[pdk] = ":" + target
    return built

def _merged_parameters(name, package, processes, parameters_files, parameters, parameters_type, descriptors, children, layout, file_binary_visibility):
    """Builds the deterministic binary parameter files (`.binpb`) by PDK.

    Stage 1 compiles each PDK's raw file of `parameters_files` (if any) via
    `_block_proto_binary` (`name_<pdk>_parameters_file_binary`), so a
    comment-only edit reruns Stage 1 alone. Stage 2 merges inline
    `parameters` and fills in a parent's `children` via
    `//ledare/params:merge_parameters --kind=parameters` (`_block_parameters`),
    writing `name_<pdk>_parameters.binpb`.
    """
    built = {}
    for pdk in processes:
        target = name + "_" + pdk + "_parameters"
        if native.existing_rule(target):
            fail("%s: the package already has a rule %s, which is the name of the block's parameters on %s" % (name, target, pdk))
        file = parameters_files.get(pdk)
        file_bin = None
        if file:
            file_bin = name + "_" + pdk + "_parameters_file_binary"
            _block_proto_binary(
                name = file_bin,
                allow_extensions = True,
                allow_partial = True,
                descriptors = descriptors,
                kind = "parameters",
                message = parameters_type,
                out = name + "_" + pdk + "_parameters_file.binpb",
                src = file,
                visibility = file_binary_visibility,
            )
            file_bin = ":" + file_bin
        _block_parameters(
            name = target,
            out = target + ".binpb",
            descriptors = descriptors,
            message = parameters_type,
            source = "//%s:%s on %s" % (package, name, pdk),
            file_binary = file_bin,
            values = json.encode(parameters.get(pdk, {})),
            children = children,
            layoutless = not layout,
            pdk = pdk,
        )
        built[pdk] = ":" + target
    return built

def _quoted(text):
    """`text` as one argument of a test's or a binary's `args`.

    Bazel replaces `$(...)` and `$$` in them, then splits them as a shell
    would.
    """
    return "'" + text.replace("$", "$$").replace("'", "'\\''") + "'"

# The checks that DRC's action runs, which the DRC test reads: `drc`, and
# the hazards that a deck answers (`deck` in CHECKS).
_DRC_CHECKS = ["drc"] + [check for check, rules in CHECKS.items() if rules.deck and check != "drc"]

def _listed_arguments(ctx, info, pdk, checks, path_of = _rlocationpath):
    """`--listed=<check>|<path>` arguments and their binary Files for `checks` on `pdk`."""
    by_check = info.exceptions.get(pdk, {})
    args = []
    files = []
    for check in checks:
        file = by_check.get(check)
        if file:
            args.append("--listed=%s|%s" % (check, path_of(ctx, file)))
            files.append(file)
    return struct(args = args, files = files)

def _listed_child_arguments(ctx, children, pdk, checks):
    """`--listed-child=<target>|<check>|<rlocation>` arguments and their binary Files, deduplicated by child target."""
    args = []
    files = []
    seen = {}
    for child in [found.info for found in children.values()]:
        if child.block in seen:
            continue
        seen[child.block] = True
        by_check = child.exceptions.get(pdk, {})
        for check in checks:
            file = by_check.get(check)
            if file:
                args.append("--listed-child=%s|%s|%s" % (child.block, check, _rlocationpath(ctx, file)))
                files.append(file)
    return struct(args = args, files = files)

def _drc_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    check_process(info, ctx.attr.pdk)
    drc = ctx.attr.drc[LedareDrcInfo]
    signoff = ctx.attr.signoff[DefaultInfo].files.to_list()[0]
    listed = _listed_arguments(ctx, info, ctx.attr.pdk, _DRC_CHECKS)
    guideline_file = info.guideline_files.get(ctx.attr.pdk)
    guideline_args = ["--listed-guidelines=" + _rlocationpath(ctx, guideline_file)] if guideline_file else []
    guideline_files = [guideline_file] if guideline_file else []
    out = _arguments_file(ctx, [
        "drc",
        "--report=" + _rlocationpath(ctx, drc.report),
        "--files=" + _rlocationpath(ctx, drc.files),
        "--signoff-report=" + _rlocationpath(ctx, signoff),
    ] + listed.args + guideline_args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, drc.report, drc.files, signoff] + listed.files + guideline_files),
    )]

# The DRC test's arguments, a file of them, one a line, which the test reads
# (`@` and its path in the runfiles; see the tests' answers program,
# ledare/signoff/answers_tests): DRC's
# report and the directory of KLayout's report of where each violation is,
# from its LedareDrcInfo, with them in its runfiles, and the target's
# extracted exceptions for `drc`, the hazards that a deck answers on the
# process, and package-deck guidelines, from its LedareBlockInfo. Which of a
# deck's rules are a hazard's the test reads from the PDK's descriptor, a
# dependency of its own, not from these.
_drc_arguments = rule(
    implementation = _drc_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The layout's `name_<pdk>_drc_report`.
        "drc": attr.label(mandatory = True, providers = [LedareDrcInfo]),
        "pdk": attr.string(mandatory = True),
        "signoff": attr.label(mandatory = True),
    },
)

def _lvs_arguments_impl(ctx):
    lvs = ctx.attr.lvs[LedareLvsInfo]
    out = _arguments_file(ctx, [
        "lvs",
        "--report=" + _rlocationpath(ctx, lvs.report),
        "--netgen_report=" + _rlocationpath(ctx, lvs.netgen_report),
    ])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, lvs.report, lvs.netgen_report]),
    )]

# The LVS test's arguments, a file of them, as `_drc_arguments`: LVS's
# reports, from its LedareLvsInfo, with them in its runfiles.
_lvs_arguments = rule(
    implementation = _lvs_arguments_impl,
    attrs = {
        # The layout's `name_<pdk>_lvs_report`.
        "lvs": attr.label(mandatory = True, providers = [LedareLvsInfo]),
    },
)

def _layout_targets(name, block, pdk, unfinished_exceptions = "", spec = True, unsimulated = []):
    """A block's layout on `pdk`, what checks it, and its GDS for others.

    The layout's rule reads the layout, a diagram or a script, and the
    parameters on `pdk` from the block's LedareBlockInfo, and the rules that
    check the layout read its files from its LedareLayoutInfo
    (ledare/layout/layout.bzl): DRC and LVS are build actions, whose
    reports their tests read. What is chosen when BUILD files load is
    stated here: the targets' names and their outputs', which other targets
    name as files, the tests' sizes and dependencies, and whether the block
    is unfinished on `pdk` or has a spec. Whether the block has a layout is
    known then too: call this only for one that has. See `ledare_block` for
    each target.

    Args:
      name: The targets' prefix, `<block>_<pdk>`.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      pdk: The process, one of the block's.
      unfinished_exceptions: The target's `exceptions` file path where the
        target is unfinished on `pdk`, which `name_gds` then fails to build
        naming; empty for none.
      spec: Whether the block has a spec: without one, nothing can judge
        it, so `name_gds` fails to build, saying so.
      unsimulated: The kinds of simulation that the block's spec checks
        leave out (`unsimulated`), which `name_gds` then fails to build
        with, as nothing has judged its statistics; empty for none.
    """

    # The layout's targets are private to the package: elsewhere, a layout is
    # only used through name_<pdk>_gds, which fails to build, printing the
    # entries, if the block is unfinished there.
    private = ["//visibility:private"]
    _layout_reference(
        name = name + "_layout_reference",
        testonly = True,
        block = block,
        pdk = pdk,
        visibility = private,
    )
    layout = ":" + name + "_layout"
    gds = name + ".gds"
    block_layout(
        name = name + "_layout",
        block = block,
        pdk = pdk,
        gds = gds,
        cells = name + "_cells.binpb",
        drawing = name + "_drawing.binpb",
        spice = name + ".spice",
        circuit = name + "_circuit.binpb",
        # What a block drawn from its stick diagram reads of the variant
        # beside its parameters, as Stick's programs read it.
        parameters_binary = ":" + name + "_parameters_binary",
        schematic_circuit = ":" + name + "_schematic_circuit",
        pdk_descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
        visibility = private,
    )

    # What each of the actions that draw a block from its stick diagram
    # wrote, which `bazel build` of this shows: the rows' declarations and
    # the statements that they draw by, the rows placed, and the expansion,
    # in binary and as text (ledare/layout/stick/diagram.py). None for a
    # layout of Python's.
    native.filegroup(
        name = name + "_stick",
        srcs = [layout],
        output_group = "stick",
        visibility = private,
    )

    # What each drawing of a block drawn from its stick diagram chose, in
    # the diagram's names, as text (ledare/layout/stick/choices.proto): the
    # block's own lowering's, `name_choices.txtpb`, and each subcell's, in
    # its level's directory, `name_stick_level_<k>_choices/<def>/`, which
    # its drawing writes beside its cell, adding no solve. None for any
    # other layout. Of the package's own visibility, not the layout's
    # private one, as a report of the drawing is no layout, which others
    # use through name_<pdk>_gds alone: framework_tests' draw report is
    # held to it.
    native.filegroup(
        name = name + "_choices",
        srcs = [layout],
        output_group = "choices",
    )

    # The command lines of the layout's own drawings, the block's and each
    # subcell's, as its actions ran them, with every file that they read
    # (`_files`), and their manifest (ledare/layout/layout.bzl,
    # `_drawing_lines`): what a fixture's test of its drawer's lines in a
    # tool's process reads (ledare/layout/drawer_lines.py).
    native.filegroup(
        name = name + "_drawing_lines_files",
        testonly = True,
        srcs = [layout],
        output_group = "drawing_lines_files",
        # Built only by a test of a drawer's lines, as `bazel build //...`
        # builds none of them.
        tags = ["manual"],
        visibility = private,
    )
    native.filegroup(
        name = name + "_drawing_lines",
        testonly = True,
        srcs = [layout],
        output_group = "drawing_lines",
        # Built only by a test of a drawer's lines, as `bazel build //...`
        # builds none of them.
        tags = ["manual"],
        visibility = private,
    )

    # What the host's action of a block drawn from its procedural layout
    # wrote, which `bazel build` of this shows: the rows' declarations, the
    # statements that they draw by, the rows placed and the `Expanded`, in
    # binary, and its outputs as text (ledare/layout/procedural/
    # script_layout.rs). None for any other layout.
    native.filegroup(
        name = name + "_layout_script",
        srcs = [layout],
        output_group = "layout_script",
        visibility = private,
    )

    # The GDS as drawn and as filled, the files that the PDK's tools read,
    # which framework_tests reads and writes back through ledare/layout/gds
    # to show that the GDS crate keeps them. A test's alone, as no other
    # package uses a layout but through name_<pdk>_gds.
    native.filegroup(
        name = name + "_gds_files",
        testonly = True,
        srcs = [layout],
        output_group = "gds",
        visibility = [Label("//framework_tests/private:__pkg__")],
    )

    # LVS runs at the same time as extraction, and the LVS test and the spec
    # test after layout read its report.
    layout_lvs(
        name = name + "_lvs_report",
        layout = layout,
        report = name + "_lvs_report.binpb",
        netgen_report = name + "_lvs.report",
        visibility = private,
    )
    layout_extraction(
        name = name + "_extraction",
        layout = layout,
        extracted = name + "_extracted.spice",
        visibility = private,
    )

    # An image of the layout, for people and agents to look at. Built
    # only on request, also if the block fails its checks.
    render = Label("//ledare/view/layout:render")
    native.genrule(
        name = name + "_render",
        srcs = [gds],
        outs = [name + ".png"],
        cmd = " ".join([
            "$(execpath %s)" % render,
            "--gds=$<",
            "--pdk=" + pdk,
            "--out=$@",
        ]),
        tools = [render],
        tags = ["manual"],
        visibility = private,
    )

    # A Mask-only page that shows the filled GDS with KLayout layer properties
    # plus Devices and Nets highlighting from the block's cells and circuit, to
    # pan and zoom in a browser or a T3 Code reply. Built only on request, as
    # the render is.
    layer_files = Label("//ledare/pdk:%s_klayout_layer_files" % pdk)
    layout_view(
        name = name + "_gds_view",
        html = name + "_gds_view.html",
        layer_files = layer_files,
        layout = layout,
        mask_only = True,
        pdk_descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
        tags = ["manual"],
        visibility = private,
    )

    # framework_tests reads every block's view, whose regions it holds
    # (framework_tests/private/layout_view_regions_test.py).
    layout_view(
        name = name + "_view",
        html = name + "_view.html",
        layer_files = layer_files,
        layout = layout,
        pdk_descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
        summary = name + "_view_summary.txt",
        tags = ["manual"],
        visibility = [Label("//framework_tests/private:__pkg__")],
    )
    layout_gds(
        name = name + "_gds",
        layout = layout,
        unfinished_exceptions = unfinished_exceptions,
        unsimulated = unsimulated,
        validations = [block],
        without_spec = not spec,
        # Not built by `bazel build //...`, only by what needs it.
        tags = ["manual"] if unfinished_exceptions or unsimulated or not spec else [],
    )

    # DRC runs whichever of Magic and KLayout the PDK's descriptor names,
    # with the PDK's decks, as a build action, as LVS does; the DRC test
    # reads its report, by what the block lists, and tells a hazard's rules
    # from DRC's own by the PDK's answers, from its sign-off file, which
    # no action loads.
    layout_drc(
        name = name + "_drc_report",
        layout = layout,
        report = name + "_drc_report.binpb",
        files = name + "_drc_files",
        visibility = private,
    )
    _drc_arguments(
        name = name + "_drc_arguments",
        testonly = True,
        block = block,
        drc = ":" + name + "_drc_report",
        signoff = ":" + name + "_signoff_report",
        pdk = pdk,
        tags = ["manual"],
        visibility = private,
    )

    # The tests' answers program, which reads the PDK's descriptor and
    # sign-off file by its name, as pdk.py and signoff.py read them.
    _layout_check_test(
        "drc",
        name = name + "_drc",
        size = "small",
        args = ["@$(rlocationpath :" + name + "_drc_arguments)"],
        data = [
            ":" + name + "_drc_arguments",
            Label("//ledare/pdk:" + pdk + "_descriptor_binpb"),
            Label("//ledare/pdk:" + pdk + "_signoff_binpb"),
        ],
    )
    _lvs_arguments(
        name = name + "_lvs_arguments",
        testonly = True,
        lvs = ":" + name + "_lvs_report",
        tags = ["manual"],
        visibility = private,
    )
    _layout_check_test(
        "lvs",
        name = name + "_lvs",
        size = "small",
        args = ["@$(rlocationpath :" + name + "_lvs_arguments)"],
        data = [":" + name + "_lvs_arguments"],
    )

def _symmetry_readings_impl(ctx):
    # What the pool's planning is given, by which the program binds the pool
    # (`PoolIdentity`): a block without a spec declares no DC state and has
    # no requirements, and the check, given no --spec-file, says so of the
    # drops; and the pool.
    given = symmetry_inputs(ctx)
    files = file_arguments(given.files)
    pool = pool_reading_files(ctx.attr.simulations[SimulationsInfo])
    readings = ctx.actions.declare_file(ctx.label.name + ".binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr._reader[DefaultInfo].files_to_run,
        args = given.args + files.args + pool.args + ["--readings=" + readings.path],
        inputs = files.files + pool.files,
        outputs = [readings],
        mnemonic = "LedareSymmetryReadings",
        progress_message = "Reading the calibration of %{label}",
    )
    return [DefaultInfo(files = depset([readings]))]

# The symmetry check's readings, `<name>.binpb` (ledare/signoff/readings.proto's
# `SymmetryReadings`), a build action (ledare/signoff/symmetry/read_rust.rs,
# one program for every block and PDK, which carries none of the block's
# code) given what the pool's planning is given (`symmetry_inputs`): the
# netlist extracted from the layout, from its extraction's
# LedareExtractionInfo, which must be of the layout, and the layout's
# circuit and process, from its LedareLayoutInfo; the block's parameters,
# its spec of data's hooks and its requirements on the process, from its
# LedareBlockInfo; the PDK's descriptor, its estimates of a mismatch and the
# coefficients of its estimates of each finger's stress; and the
# calibration's simulations, from the pool (`pool_reading_files`). It
# writes what the report reads of them: the netlist parsed, what the spec
# says of its typical DC state, and the calibration reduced. Bazel keys the
# report on its bytes alone of what the spec, the netlist and the pool give,
# so that an edit of the block's code, its spec or the calibration's
# planning that leaves them the same reruns no report
# (proposals/done/layout_in_rust.md, step 16c).
_symmetry_readings = rule(
    implementation = _symmetry_readings_impl,
    attrs = dict(SYMMETRY_ATTRS, **{
        # The block's `name_<pdk>_symmetry_simulations`.
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
        # ledare/signoff/symmetry/read_rust.rs.
        "_reader": attr.label(
            default = "//ledare/signoff/symmetry:read_rust",
            executable = True,
            cfg = "exec",
        ),
    }),
)

def _pool_inputs_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    extracted = extracted_netlist(ctx.label, layout, ctx.attr.extraction[LedareExtractionInfo])

    def path(file):
        return _rlocationpath(ctx, file)

    # The whole spec of data, as a sweep gives it to the programs, where
    # the pool's actions take its hooks' bundle.
    whole = info.spec_data.file if info.spec_data else None
    block_files = file_arguments(signoff_block_files(info, layout, pdk, whole), path)
    files = block_files.files + [ctx.file.pool_answers, extracted]
    listed = _arguments_file(
        ctx,
        ["--block=" + info.block, "--pdk=" + pdk] + block_files.args + [
            "--pool-answers=" + path(ctx.file.pool_answers),
            "--extracted=" + path(extracted),
        ] + estimate_arguments(info.declined_estimates, info.estimate_overrides, pdk, "mismatch"),
    )
    return [DefaultInfo(
        files = depset([listed]),
        runfiles = ctx.runfiles(files = [listed] + files),
    )]

# What a block's sign-off pools are given that a program which runs them in
# process (ledare/signoff/local_pool.py) doesn't find itself, for
# //framework_tests/private's tests that pin those programs to what the
# blocks' pools read (proposals/done/measurement_api.md, step 7e): an arguments
# file, `<name>.args`, one a line, each a file by its path in the runfiles,
# of the block's target and its process, the layout's circuit, its
# parameters, of a block with a spec its whole spec of data (`DataSpec`), as
# a sweep gives it to the programs, where the pool's actions take its hooks'
# bundle, and its use's requirements, the pool's answers of the PDK's
# limits as the block takes them, the extracted netlist, and what the block
# takes of the PDK's estimates of a mismatch, which its calibration's units
# deal; and, in its runfiles, those files. The PDK's descriptor, its
# estimates of a mismatch and the coefficients of its stress are the PDK's,
# which the program loads by its name; a parent's children, which its
# electromigration check's readings name, it doesn't give. Its one action
# writes the arguments file; it runs no program and no pool: what the pools
# simulated, which the tests hold their own to, they record apart, and
# their readings' actions' files are the tests' through
# `name_<pdk>_electromigration_readings_baseline` and
# `name_<pdk>_symmetry_readings_baseline`.
_pool_inputs = rule(
    implementation = _pool_inputs_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "extraction": attr.label(mandatory = True, providers = [LedareExtractionInfo]),
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The block's answers file of the pool's programs,
        # `name_<pdk>_pool_answers`.
        "pool_answers": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    },
)

def _symmetry_report_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    report = ctx.actions.declare_file(ctx.label.name + ".binpb")
    readings = ctx.file.readings
    descriptor = ctx.file.descriptor
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "report",
            "--circuit=" + layout.circuit.path,
            "--pdk=" + layout.pdk,
            "--descriptor=" + descriptor.path,
            "--readings=" + readings.path,
            "--report=" + report.path,
        ],
        inputs = [layout.circuit, descriptor, readings],
        outputs = [report],
        mnemonic = "LedareSymmetryReport",
        progress_message = "Comparing the parasitics of %{label}",
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The symmetry check's report, `<name>.binpb`, a build action that writes
# it whether or not the layout passes (`report` of
# ledare/signoff/symmetry/symmetry_report.rs, one program for every block
# and PDK, which carries none of the block's code): of the layout's circuit
# and process, from its LedareLayoutInfo, the PDK's descriptor, and its
# readings (`_symmetry_readings`), whose cards it reads in place of the
# extracted netlist; not what the block lists, which its test reads.
_symmetry_report = rule(
    implementation = _symmetry_report_impl,
    attrs = {
        # The PDK's descriptor, compiled, which the program is given.
        "descriptor": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The block's `name_<pdk>_symmetry_readings`.
        "readings": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The check's program, ledare/signoff/symmetry:symmetry_report.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    },
)

# The checks that the symmetry test reads (`CHECKS` in ledare/listing.bzl):
# the parasitics and the groups' parasitic rules but the drops, and the drops.
_SYMMETRY_CHECKS = ["symmetry", "drops"]

def _symmetry_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    check_process(info, ctx.attr.pdk)
    report = ctx.file.report
    listed = _listed_arguments(ctx, info, ctx.attr.pdk, _SYMMETRY_CHECKS)
    out = _arguments_file(ctx, [
        "symmetry",
        "--report=" + _rlocationpath(ctx, report),
    ] + listed.args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report] + listed.files),
    )]

# The symmetry test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see signoff/reading_tests):
# the check's report, which says what the spec declares, and the target's
# extracted exceptions for `symmetry` and `drops` on the process, from its
# LedareBlockInfo. With the report and extracted exceptions in its runfiles.
_symmetry_arguments = rule(
    implementation = _symmetry_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
        # The layout's `name_<pdk>_symmetry_report`.
        "report": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    },
)

def _tested_cells(children, pdk):
    """The cells on `pdk` of a block's `children`, at any depth.

    Each child's cells as its own layout action drew them, at the parameters
    of its target, which its own matching test checks, from its `name_cells`
    (`_children_of`'s `cells`): those that the parent's layout action placed,
    which the parent's matching action reads rather than drawing the child
    again, its routing's solves included, once per ancestor.

    Args:
      children: Dict from a field to its child, as `_children_of` gives it.
      pdk: The process.

    Returns:
      The Files, each once, a parent's children's before theirs.
    """
    found = []
    level = [children]

    # Starlark has no recursion: a level of the hierarchy a pass, as deep
    # as any block's hierarchy goes.
    for _ in range(100):
        if not level:
            break
        below = []
        for found_children in level:
            for child in found_children.values():
                cells = child.cells.get(pdk)
                if cells and cells not in found:
                    found.append(cells)
                below.append(child.info.children)
        level = below
    if level:
        fail("a block's children are nested more than 100 deep")
    return found

def _matching_origins_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    parameters_file = info.parameters_files[pdk]
    check_layout(info)

    # The schematic generator alone: the action builds the schematic and
    # reads nothing of the layout, so that an edit of the layout's source,
    # its descriptors or its programs reruns no origins.
    origins = ctx.actions.declare_file(ctx.label.name + ".binpb")
    others = _other_arguments(ctx.attr.block, _path)
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "origins",
            "--generator=" + info.generator.path,
            "--parameters-file=" + parameters_file.path,
            "--pdk=" + pdk,
        ] + others.args + [
            "--origins=" + origins.path,
        ],
        inputs = depset([info.generator, parameters_file] + others.files).to_list(),
        outputs = [origins],
        mnemonic = "LedareMatchingOrigins",
        progress_message = "Finding whose code the modules of %{label} are",
    )
    return [DefaultInfo(files = depset([origins]))]

# Whose code each module that a block places is, `<name>.binpb`, a binary
# MatchingOrigins, which the block's matching report reads (`origins` of
# ledare/signoff/matching/matching_origins.py, run by `runner`, which
# imports the block's code): the block's schematic built of its schematic
# generator and parameters on the process, from its LedareBlockInfo, each
# module that it places classified by `--other`, whose code each other
# block that it depends on is, as the children test gets them, as the
# `_depended_on` aspect gathers them. An action of its own, so that an edit
# of a block's code reruns the report only where it changes what this
# writes (decisions/signoff.md, "The matching check reads whose code
# each placed module is from a file of its own, ...").
_matching_origins = rule(
    implementation = _matching_origins_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
        "pdk": attr.string(mandatory = True),
        # The origins' program, ledare/signoff/matching/matching_origins.py
        # as a binary that imports the block's code and its PDK's
        # descriptor.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    },
)

def _matching_report_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)

    # The block's layout, which its layout action drew: the check reads its
    # cells and the circuit beside them rather than drawing it.
    drawn = ctx.attr.drawn[LedareLayoutInfo]
    process = layout_process(ctx.label, info, drawn)
    if process != pdk:
        fail("%s: the layout is %s's on %s, not on %s" % (ctx.label, info.block, process, pdk))

    # The cells of the blocks that it places, at any depth, as their own
    # layout actions drew them, which their own tests check: the check
    # reads them rather than drawing them again.
    tested = _tested_cells(info.children, pdk)
    report = ctx.actions.declare_file(ctx.label.name + ".binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "report",
            "--pdk=" + pdk,
            "--descriptor=" + ctx.file.descriptor.path,
            "--signoff=" + ctx.file.signoff.path,
            "--cells=" + drawn.cells.path,
            "--circuit=" + drawn.circuit.path,
        ] + [
            "--tested=" + file.path
            for file in tested
        ] + [
            "--origins=" + ctx.file.origins.path,
            "--answers=" + ctx.file.answers.path,
            "--report=" + report.path,
        ],
        inputs = depset([ctx.file.descriptor, ctx.file.signoff, drawn.cells, drawn.circuit, ctx.file.origins, ctx.file.answers] + tested).to_list(),
        outputs = [report],
        mnemonic = "LedareMatchingReport",
        progress_message = "Measuring the matched groups of %{label}",
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The matching check's report, `<name>.binpb`, a build action that
# writes it whether or not the layout passes (`report` of
# ledare/signoff/matching/matching_report.rs, one program for every block
# and PDK, which carries no block's code, given the PDK's descriptor and
# sign-off file, whose poly's resistance its wiring reads): as `--cells`
# and `--circuit`, the cells that the block's
# layout action drew and the circuit beside them, from its
# LedareLayoutInfo, which the check reads rather than drawing the layout;
# as `--tested`, the cells that the layout actions of the blocks that it
# places, at any depth, drew at their targets' parameters, which their own
# tests check, from its LedareBlockInfo's children (`_tested_cells`), which
# the check reads rather than drawing them again; and as `--origins`, whose
# code each module that it places is (`_matching_origins`), so that a cell
# that another block's code made and that no test of its own checks fails
# it. Not what the block lists, which its test reads.
_matching_report = rule(
    implementation = _matching_report_impl,
    attrs = {
        # The PDK's catalogue filled from Ledare's estimates of the check's
        # figures, `//ledare/pdk:<pdk>_matching_answers`
        # (ledare/pdk/answers.bzl).
        "answers": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The PDK's descriptor, compiled, which the program is given.
        "descriptor": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The block's `name_<pdk>_layout`, whose cells and circuit the check
        # reads.
        "drawn": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The block's `name_origins`, whose code each placed module is.
        "origins": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "pdk": attr.string(mandatory = True),
        # The check's program, ledare/signoff/matching:matching_report.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        # The PDK's sign-off file, compiled, whose poly's resistance the
        # same wiring meshes a net's poly at.
        "signoff": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    },
)

def _matching_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    report = ctx.file.report
    listed = _listed_arguments(ctx, info, ctx.attr.pdk, ["matching"])
    out = _arguments_file(ctx, [
        "matching",
        "--report=" + _rlocationpath(ctx, report),
    ] + listed.args + _estimates_taken(info, ctx.attr.pdk, "matching"))
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report] + listed.files),
    )]

# The matching test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see signoff/reading_tests):
# the check's report, and the target's extracted exceptions for `matching` on
# the process, from its LedareBlockInfo. With the report and extracted
# exceptions in its runfiles.
_matching_arguments = rule(
    implementation = _matching_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
        # The check's `<name>_report`.
        "report": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    },
)

def _matching_check(name, block, pdk, drawn):
    """A matching check: its origins, its report and its test.

    Args:
      name: The test; its targets are `name_origins_tool`, `name_origins`,
        `name_report` and `name_arguments`.
      block: The block's `name`.
      pdk: The process.
      drawn: The block's `name_<pdk>_layout`, whose cells and circuit the
        check reads.
    """
    private = ["//visibility:private"]
    descriptor = Label("//ledare/pdk:" + pdk + "_descriptor")

    # The origins' program, which imports the block's code, by whose layout
    # it builds the schematic, to say whose code each module that it places
    # is: the check's program imports no block's code.
    py_binary(
        python_version = PYTHON_VERSION,
        name = name + "_origins_tool",
        testonly = True,
        main_module = "ledare.signoff.matching.matching_origins",
        deps = [Label("//ledare/signoff/matching:matching_origins"), block, descriptor],
        tags = ["manual"],
        visibility = private,
    )
    _matching_origins(
        name = name + "_origins",
        testonly = True,
        block = block,
        pdk = pdk,
        runner = ":" + name + "_origins_tool",
        tags = ["manual"],
        visibility = private,
    )

    _matching_report(
        name = name + "_report",
        testonly = True,
        answers = Label("//ledare/pdk:%s_matching_answers" % pdk),
        block = block,
        descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
        drawn = drawn,
        origins = ":" + name + "_origins",
        pdk = pdk,
        # It draws nothing and carries no block's code: it reads the cells
        # and the circuit that the block's layout action wrote, the cells
        # that its children's drew, whose code each placed module is, and
        # the `matching` that it holds the groups to, filled from Ledare's
        # estimates, from the PDK's answers file of it.
        runner = Label("//ledare/signoff/matching:matching_report"),
        signoff = Label("//ledare/pdk:%s_signoff_binpb" % pdk),
        tags = ["manual"],
        visibility = private,
    )
    _matching_arguments(
        name = name + "_arguments",
        testonly = True,
        block = block,
        pdk = pdk,
        report = ":" + name + "_report",
        tags = ["manual"],
        visibility = private,
    )
    _layout_check_test(
        "matching",
        name = name,
        size = "small",
        args = ["@$(rlocationpath :" + name + "_arguments)"],
        data = [":" + name + "_arguments"],
    )

# The checks that read the electromigration check's pool, that check's own
# among them, by their keys in CHECKS (ledare/listing.bzl), the commands
# of the tests' program that judges their reports (signoff/reading_tests):
# each one's
# program, and what its action and test read beside the circuit that the
# layout action drew, the block's spec and the pool (decisions/
# signoff.md, "The checks that read the electromigration check's pool,
# that check among them, share one pair of rules, ..."):
# - `answers`: the set of readers (`ANSWERS` in ledare/pdk/answers.bzl)
#   whose answers file of the PDK its action reads, the PDK's answers that
#   it reads filled from Ledare's estimates of its figures, or "" for a
#   check that reads none; every check reads the pool's programs' too, its
#   electromigration limits filled from those that the pool's planning
#   reads, but the electromigration check, whose own holds them
#   (`_planned_answers`);
# - `program`: the library of its program, of which `_layout_checks` makes
#   a binary with the block's code and its PDK, whose main module is the
#   program's `<program>_run`, which holds BLAS and OpenMP to one thread
#   (`threads_main`, ledare/threads.bzl); of a check whose program is
#   Rust's (`binary`), the library whose `measure` a sweep calls, which
#   runs that program as a process (ledare/signoff/pool_program.py);
# - `binary`, of a check whose program is Rust's (proposals/done/
#   layout_in_rust.md, step 16d): the program, one for every block and
#   PDK, which its action runs itself and gives the PDK's descriptor and,
#   where it loads it (`signoff`), its sign-off file, so that it carries
#   no PDK's files; absent of the others;
# - `plans`: whether it plans the pool that the others read, the
#   electromigration check's (`electromigration_simulations`, whose
#   planner, a Rust program apart from its report's, the rule names);
# - `signoff`: whether its program loads the PDK's sign-off file, as only
#   those that read its answers do (decisions/pdks_and_tools.md, "A sign-off
#   answer is in a file that only its readers load, ...");
# - `cells`: the cells that the layout action drew;
# - `children`: the parent's children, by which the action names the child
#   whose cell holds a shortfall, and what their own targets list, which the
#   test reads (decisions/signoff.md, "A block of blocks is measured
#   flat, ..."): the electromigration check's alone, as what the others
#   measure from has no children (`Given` in
#   ledare/signoff/pool.py), nor their command line; the readings action
#   reads them, and gives the check the child that each instance places
#   (`children` in readings.proto);
# - `memory`: what its action reserves, in MB (`single_cpu_action`);
# - `channels`, the hot carrier check's alone: that it plans a pool of its
#   own beside the electromigration check's, which it reads too, each
#   MOSFET's channel current over the activities' periods
#   (`<block>_<pdk>_<check>_simulations`, `channel_simulations`);
# - its action's mnemonic and progress message;
# A sweep runs each check here but the one that plans the pool: it calls
# the check's function of what it measures from, its program's `measure`,
# which the program's command line calls too (the sweep's `--pool-check`;
# ledare/sweep/sweep.py), records each report in its field of the sweep's
# record named by the check's key (VariantReport in
# ledare/sweep/sweep.proto), and counts its shortfalls in its `volts`
# column by the tests' program's mode of that key (`reading counts`,
# ledare/signoff/reading_tests/counts.rs), as the electromigration check's
# in its `em` column.
_POOL_CHECKS = {
    # Each diode's forward bias against the voltage check's figure of its
    # junction, a guideline that reads each terminal's voltage.
    "diode_bias": struct(
        answers = "voltages",
        program = Label("//ledare/signoff/diode_bias:diode_bias_program"),
        binary = Label("//ledare/signoff/diode_bias:diode_bias_report"),
        plans = False,
        signoff = True,
        cells = False,
        children = False,
        memory = 512,
        mnemonic = "LedareDiodeBiasReport",
        progress_message = "Holding the diodes of %{label} reverse-biased",
    ),
    "electromigration": struct(
        answers = "electromigration",
        program = Label("//ledare/signoff/electromigration"),
        binary = Label("//ledare/signoff/electromigration:electromigration_report"),
        plans = True,
        signoff = False,
        cells = True,
        children = True,
        # The action's peak in Bazel's execution log, at most 553 MB over
        # the 57 reports (the Miller OTA's on gf180mcuD, commit 1ac7d29a4).
        memory = 1024,
        mnemonic = "LedareElectromigrationReport",
        progress_message = "Measuring the current in the wires of %{label}",
    ),
    "high_voltage_wells": struct(
        answers = "",
        program = Label("//ledare/signoff/high_voltage_wells:high_voltage_wells_program"),
        binary = Label("//ledare/signoff/high_voltage_wells:high_voltage_wells_report"),
        plans = False,
        signoff = True,
        cells = True,
        children = False,
        memory = 512,
        mnemonic = "LedareHighVoltageWellsReport",
        progress_message = "Measuring the voltages of the wells of %{label}",
    ),
    # Each MOSFET at its class's least length that conducts at a high V_DS,
    # each NMOS at it whose current reverses, and each that the block
    # states aging-critical, a guideline that reads each terminal's current
    # and voltage.
    "hot_carriers": struct(
        answers = "hot_carriers",
        program = Label("//ledare/signoff/hot_carriers:hot_carriers_program"),
        binary = Label("//ledare/signoff/hot_carriers:hot_carriers_report"),
        plans = False,
        # Its program reads the PDK's answers of the check filled from
        # Ledare's estimates, its answers file (`answers`), and no sign-off
        # file, as its Python's action read none.
        signoff = False,
        cells = False,
        children = False,
        memory = 512,
        channels = True,
        mnemonic = "LedareHotCarriersReport",
        progress_message = "Holding the least-length MOSFETs of %{label} to hot carriers' figures",
    ),
    # A run of poly narrower than a width whose DC drop is critical, a
    # guideline beside `poly_currents`' figure, which the same code holds.
    "narrow_poly": struct(
        answers = "narrow_poly",
        program = Label("//ledare/signoff/poly_currents:narrow_poly_program"),
        binary = Label("//ledare/signoff/poly_currents:narrow_poly_report"),
        plans = False,
        # Its program reads the PDK's answers of the check filled from
        # Ledare's estimates, its answers file (`answers`), and no sign-off
        # file, as its Python's action read none.
        signoff = False,
        cells = True,
        children = False,
        memory = 1024,
        mnemonic = "LedareNarrowPolyReport",
        progress_message = "Measuring the width and the DC drop of the poly of %{label}",
    ),
    # Each run of poly's current per um of its width, poly meshed in each
    # net's network by the poly checks' crate, whose peak memory it
    # reserves.
    "poly_currents": struct(
        answers = "poly_currents",
        program = Label("//ledare/signoff/poly_currents:poly_currents_program"),
        binary = Label("//ledare/signoff/poly_currents:poly_currents_report"),
        plans = False,
        signoff = False,
        cells = True,
        children = False,
        memory = 1024,
        mnemonic = "LedarePolyCurrentsReport",
        progress_message = "Measuring the current in the poly of %{label}",
    ),
    # The current that the PDK prefers in a resistor, a guideline beside
    # `resistor_currents`' figure, which the same code holds.
    "preferred_resistor_currents": struct(
        answers = "",
        program = Label("//ledare/signoff/resistor_currents:preferred_resistor_currents_program"),
        binary = Label("//ledare/signoff/resistor_currents:preferred_resistor_currents_report"),
        plans = False,
        signoff = True,
        cells = False,
        children = False,
        memory = 512,
        mnemonic = "LedarePreferredResistorCurrentsReport",
        progress_message = "Holding the resistors of %{label} to the current that the PDK prefers",
    ),
    "resistor_currents": struct(
        answers = "",
        program = Label("//ledare/signoff/resistor_currents:resistor_currents_program"),
        binary = Label("//ledare/signoff/resistor_currents:resistor_currents_report"),
        plans = False,
        signoff = True,
        cells = False,
        children = False,
        memory = 512,
        mnemonic = "LedareResistorCurrentsReport",
        progress_message = "Measuring the current in the resistors of %{label}",
    ),
    "voltages": struct(
        answers = "voltages",
        program = Label("//ledare/signoff/voltages:voltages_program"),
        binary = Label("//ledare/signoff/voltages:voltages_report"),
        plans = False,
        signoff = False,
        cells = False,
        children = False,
        memory = 512,
        mnemonic = "LedareVoltagesReport",
        progress_message = "Measuring the voltages across the devices of %{label}",
    ),
}

# The checks of `_POOL_CHECKS` that a sweep runs, by their keys, which it
# counts in its `volts` column: every one but that which plans the pool, the
# electromigration check, whose column, `em`, the sweep measures itself.
_SWEPT_POOL_CHECKS = {check: traits for check, traits in _POOL_CHECKS.items() if not traits.plans}

def _library_module(label):
    """The Python module of `label`, a library of one module, by its name."""
    return "%s.%s" % (label.package.replace("/", "."), label.name)

def _pool_check_argument(check, traits):
    """A check of `_SWEPT_POOL_CHECKS` as a sweep's `--pool-check` gives it.

    "<check>|<program>|[cells]": its key, by which the tests' program counts
    its shortfalls too, its program's main module, and whether it reads the
    cells (ledare/sweep/sweep.py's `PoolCheck`).
    """
    return "%s|%s|%s" % (
        check,
        _library_module(traits.program),
        "cells" if traits.cells else "",
    )

def swept_pool_check_libraries():
    """The libraries of the swept checks' programs.

    Of `_SWEPT_POOL_CHECKS`: each program's library, which a test that runs
    them as a sweep does depends on, as a block's sweep does.

    Returns:
      A list of labels, each once.
    """
    return list({traits.program: None for traits in _SWEPT_POOL_CHECKS.values()})

def _pool_checks_listing_impl(ctx):
    checks = "".join([
        "    %r,\n" % _pool_check_argument(check, traits)
        for check, traits in _SWEPT_POOL_CHECKS.items()
    ])
    answers = "".join([
        "    %r: %r,\n" % (check, traits.answers)
        for check, traits in _SWEPT_POOL_CHECKS.items()
    ])
    ctx.actions.write(ctx.outputs.out, """\
# Generated from _POOL_CHECKS in ledare/ledare.bzl; edit it there.

# Each check that reads the electromigration check's pool beside it and
# that a sweep runs, as a block's sweep's arguments give it (--pool-check).
POOL_CHECKS: tuple[str, ...] = (
%s)

# Of each, the set of readers whose answers file of the PDK its program
# reads (ANSWERS in ledare/pdk/answers.bzl), "" for none; each reads the
# pool's programs' too.
ANSWERS: dict[str, str] = {
%s}
""" % (checks, answers))
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

# The checks that a sweep runs beside the electromigration check
# (`_SWEPT_POOL_CHECKS`) as Python constants, `<name>.py`, written by the
# same function as each block's sweep's `--pool-check` arguments
# (`_pool_check_argument`), so that a test that runs them as a sweep does
# copies none of them (ledare/sweep/sweep_test.py).
pool_checks_listing = rule(
    implementation = _pool_checks_listing_impl,
    outputs = {"out": "%{name}.py"},
)

LedareReadingsInfo = provider(
    doc = "The readings of a block's pool, one file for each check that reads them.",
    fields = {
        "files": "Each check's file of its readings (ledare/signoff/readings.proto), by its key in `_POOL_CHECKS`.",
    },
)

def _pool_report_impl(ctx):
    traits = _POOL_CHECKS[ctx.attr.check]
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    cells = [layout.cells] if traits.cells else []

    report = ctx.actions.declare_file(ctx.label.name + ".binpb")
    pool_answers = [ctx.file.pool_answers] if ctx.file.pool_answers else []
    answers = [ctx.file.answers] if ctx.file.answers else []

    # The answers files that the check's program reads, as
    # `_pool_check_answers` chooses them: its own set's, where it has one,
    # and the pool's programs', but of the check that plans the pool.
    if bool(answers) != bool(traits.answers):
        fail("%s: the %s check reads %s, but answers is %s" % (
            ctx.label,
            ctx.attr.check,
            "the PDK's answers of %s" % traits.answers if traits.answers else "no answers of its own",
            ctx.attr.answers.label if ctx.attr.answers else "unset",
        ))
    if bool(pool_answers) == traits.plans:
        fail("%s: the %s check %s, but pool_answers is %s" % (
            ctx.label,
            ctx.attr.check,
            "holds the limits in its own answers" if traits.plans else "reads the pool's programs' answers",
            ctx.attr.pool_answers.label if ctx.attr.pool_answers else "unset",
        ))

    # What the check reads of the block's spec and the pool, its
    # readings, in place of them: the report's action reads none of the
    # block's code, its spec or the pool, so that Bazel keys it on the
    # readings file's bytes (`_pool_readings`).
    readings = ctx.attr.readings[LedareReadingsInfo].files[ctx.attr.check]

    # The PDK's files that a Rust program is given, which it doesn't carry
    # (`binary` of the check's traits).
    pdk_files = []
    if getattr(traits, "binary", None):
        pdk_files = [ctx.file.descriptor] + ([ctx.file.signoff] if traits.signoff else [])
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = ["report"] + ["--cells=" + cell.path for cell in cells] + [
                   "--circuit=" + layout.circuit.path,
                   "--pdk=" + pdk,
                   "--block=" + info.block,
               ] + ["--descriptor=" + f.path for f in pdk_files[:1]] +
               ["--signoff=" + f.path for f in pdk_files[1:]] +
               ["--pool-answers=" + f.path for f in pool_answers] +
               ["--answers=" + f.path for f in answers] + [
            "--readings=" + readings.path,
            "--report=" + report.path,
        ],
        inputs = cells + [layout.circuit, readings] + pool_answers + answers + pdk_files,
        outputs = [report],
        mnemonic = traits.mnemonic,
        progress_message = traits.progress_message,
        memory = traits.memory,
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The report, `<name>.binpb`, of a check of `_POOL_CHECKS` (`check`), a
# build action that writes it whether or not the block passes (`report` of
# the check's program, `runner`): of the circuit that the layout action
# drew, and its cells where the check reads them, and its process, from the
# layout's LedareLayoutInfo; with the block's label, from its
# LedareBlockInfo; and what it reads of the block's spec and the DC states'
# and the activities' simulations in the electromigration check's pool, and
# of the hot carrier check its own pool's channels, its file of the pools'
# readings (`readings`). Not what the block lists (`known_violations`,
# `unchecked`), which its test reads.
_pool_report = rule(
    implementation = _pool_report_impl,
    attrs = {
        # The PDK's answers file of the check's set of readers
        # (`answers` of its traits), the block's own where it takes an
        # estimate that the pool's planning reads (`_planned_answers`).
        "answers": attr.label(allow_single_file = [".binpb"]),
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The check's key, one of `_POOL_CHECKS`.
        "check": attr.string(mandatory = True, values = _POOL_CHECKS.keys()),
        # The PDK's descriptor and sign-off file, compiled, which a check's
        # Rust program is given (`binary` of its traits).
        "descriptor": attr.label(allow_single_file = [".binpb"]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The PDK's answers file of the pool's programs, the block's own
        # where it takes an estimate that the pool's planning reads
        # (`_planned_answers`); none of the electromigration check, whose
        # own holds the limits.
        "pool_answers": attr.label(allow_single_file = [".binpb"]),
        # The pools' readings, `name_<pdk>_electromigration_readings`.
        "readings": attr.label(mandatory = True, providers = [LedareReadingsInfo]),
        # The check's report's program, without the block's code: a Rust
        # program (`binary` of its traits), or a binary with its PDK of the
        # check's main module under ledare/signoff.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        "signoff": attr.label(allow_single_file = [".binpb"]),
    },
)

def _pool_readings_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    checks = list(_POOL_CHECKS)
    files = {
        check: ctx.actions.declare_file("%s_%s_readings.binpb" % (ctx.attr.prefix, check))
        for check in checks
    }

    # A parent's children, by which the electromigration check's readings
    # name whose cells hold the wires that fall short, and its schematic's
    # declarations, whose instances name the child that each places.
    children = _child_arguments(info.children, pdk, _path, generators = False)
    declarations = []
    if info.children:
        schematic = ctx.attr.schematic_circuit[_SchematicCircuitInfo] if ctx.attr.schematic_circuit else None
        if not (schematic and schematic.declarations):
            fail("%s: %s places children, whose instances its readings name by its schematic's declarations, which `schematic_circuit` gives of a schematic file" % (ctx.label, info.block))
        declarations = [schematic.declarations]

    # What the pools were planned of, as their planners are given it, by
    # which the program binds them (`PoolIdentity`): the PDK's files and the
    # block's, and the pool's answers.
    given = file_arguments(
        signoff_pdk_files(ctx) + signoff_block_files(info, layout, pdk) +
        [("--declarations", found) for found in declarations] +
        [("--pool-answers", ctx.file.pool_answers)],
    )

    # The pool, and the hot carrier check's pool of channels, which no
    # session with the models that deal mismatch simulates.
    pools = [
        pool_reading_files(ctx.attr.simulations[SimulationsInfo]),
        pool_reading_files(ctx.attr.channels[SimulationsInfo], "channel", mismatch = False),
    ]
    single_cpu_action(
        ctx,
        runner = ctx.attr._runner[DefaultInfo].files_to_run,
        args = [
            "--block=" + info.block,
            "--pdk=" + pdk,
        ] + given.args + children.args + [arg for pool in pools for arg in pool.args] + [
            "--readings=%s=%s" % (check, files[check].path)
            for check in checks
        ],
        inputs = given.files + children.files + [found for pool in pools for found in pool.files],
        outputs = files.values(),
        mnemonic = "LedarePoolReadings",
        progress_message = "Reading the pool of %{label}",
        # The program reads one session's plot at a time: its peak was 271
        # MB on the largest pools, the double tail's and the StrongARM's,
        # whose readings are up to 92 MB each, and 19 MB on the buck stage's
        # (proposals/done/measurement_api.md, steps 7c and 7f).
        memory = 512,
    )
    return [
        DefaultInfo(files = depset(files.values())),
        LedareReadingsInfo(files = files),
    ]

# The readings of a block's pool, `<prefix>_<check>_readings.binpb` of each
# check of `_POOL_CHECKS`: one action (ledare/signoff/measure/pool_readings.rs,
# the program `_runner`, one for every block and PDK, which carries no
# block's code) that builds the hooks of the block's spec of data from its
# hooks' file with the runner's crate `spec_fixtures`, of its parameters and
# requirements on the process, from its LedareBlockInfo, and of the circuit
# that the layout action drew, from the layout's LedareLayoutInfo, reads
# the pool (`simulations`) at the conditions of the use that the pool's
# planning finds at the limits of the pool's programs' answers
# (`pool_answers`), and, of the hot carrier check, its own pool of channels
# (`channels`), and writes what each check reads, its children too where it
# reads them. Bazel keys each check's report action on its file's bytes
# alone of what the spec and the pool give, so that an edit of the block's
# spec or the pool's programs that leaves a check's file the same reruns
# nothing of that check.
_pool_readings = rule(
    implementation = _pool_readings_impl,
    attrs = dict(SIGNOFF_PDK_ATTRS, **{
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The hot carrier check's own pool of channels,
        # `name_<pdk>_hot_carriers_simulations`.
        "channels": attr.label(mandatory = True, providers = [SimulationsInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The PDK's answers file of the pool's programs, the block's own
        # where it takes an estimate that the pool's planning reads
        # (`_planned_answers`).
        "pool_answers": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The files' prefix, `name_<pdk>`.
        "prefix": attr.string(mandatory = True),
        # The block's `name_<pdk>_schematic_circuit`, whose declarations
        # (`name_<pdk>_declarations.binpb`) the program reads of a block
        # that places children.
        "schematic_circuit": attr.label(providers = [_SchematicCircuitInfo]),
        # The block's `name_<pdk>_electromigration_simulations`.
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
        "_runner": attr.label(
            default = "//ledare/signoff:pool_readings_rust",
            executable = True,
            cfg = "exec",
        ),
    }),
)

def _pool_arguments_impl(ctx):
    check = ctx.attr.check
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    report = ctx.file.report

    # What the block lists for the check, and, where the check reads them,
    # what its children's own targets list there, which tells which of the
    # shortfalls in their cells are theirs too.
    listed_own = _listed_arguments(ctx, info, pdk, [check])
    listed_children = _listed_child_arguments(ctx, info.children, pdk, [check]) if _POOL_CHECKS[check].children else struct(args = [], files = [])

    # The block's own figures for its devices' transients, which
    # the voltage test alone reads.
    transient_file = info.transient_figures_files.get(pdk) if check == "voltages" else None
    transient_args = ["--transient-figures=" + _rlocationpath(ctx, transient_file)] if transient_file else []
    transient_files = [transient_file] if transient_file else []
    listed = (listed_own.args +
              listed_children.args +
              _estimates_taken(info, pdk, check) +
              transient_args)
    out = _arguments_file(ctx, [
        check,
        "--report=" + _rlocationpath(ctx, report),
        "--block=" + info.block,
    ] + listed)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report] + listed_own.files + listed_children.files + transient_files),
    )]

# The arguments of the test of a check of `_POOL_CHECKS` (`check`), a file of
# them, one a line, which the test reads (`@` and its path in the runfiles;
# see signoff/reading_tests): the check's
# report, which says what the
# spec declares; the block's label, the target's extracted exceptions for the
# check on the process, and, where the check reads its children, each child's
# extracted exceptions there, by the child's target, from its
# LedareBlockInfo. With the report and extracted exceptions in its runfiles.
# The layout (`layout`) gives the process.
_pool_arguments = rule(
    implementation = _pool_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The check's key, one of `_POOL_CHECKS`, the command of the tests'
        # programs that judges its report (`_layout_check_test`).
        "check": attr.string(mandatory = True, values = _POOL_CHECKS.keys()),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The layout's report of the check.
        "report": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    },
)

def _planned_answers_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    taken = planned_estimate_arguments(info.declined_estimates, info.estimate_overrides, ctx.attr.pdk)
    if not taken:
        return [DefaultInfo(files = ctx.attr.shared[DefaultInfo].files)]
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    answers_action(ctx, out, taken)
    return [DefaultInfo(files = depset([out]))]

# The PDK's answers file of a set of readers that reads the estimates that
# the pool's planning reads (`planned` in ANSWERS, ledare/pdk/answers.bzl),
# as the block takes them: the PDK's own (`shared`), where the block takes
# none, so that its actions read the same file as every such block's, and
# otherwise, `<name>.binpb`, the block's, which an action writes from its
# arguments of what it takes, without why (`planned_estimate_arguments`
# in ledare/listing.bzl), so that a block's decline or override of a column
# that planning reads reaches the pool's actions, and of a check's figure
# alone none of them (decisions/pdks_and_tools.md, "A check's figure that
# the PDK leaves out is filled from Ledare's estimate ...").
_planned_answers = rule(
    implementation = _planned_answers_impl,
    attrs = dict(ANSWERS_ATTRS, **{
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
        # The PDK's `//ledare/pdk:<pdk>_<answers>_answers`.
        "shared": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    }),
)

def _block_answers(name, block, pdk, answers):
    """The block's `_planned_answers` of `answers`' set on `pdk`, `name`.

    Args:
      name: The target.
      block: The block's `name`.
      pdk: The process.
      answers: A key of ANSWERS whose `planned` is set.
    """
    inputs = answers_inputs(pdk, answers)
    _planned_answers(
        name = name,
        testonly = True,
        block = block,
        pdk = pdk,
        shared = Label("//ledare/pdk:%s_%s_answers" % (pdk, answers)),
        descriptor = inputs.descriptor,
        signoff = inputs.signoff,
        estimates = inputs.estimates,
        planned = inputs.planned,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )

def _pool_check_answers(prefix, pdk, check):
    """The answers files that a check of `_POOL_CHECKS` reads on `pdk`.

    Args:
      prefix: The prefix of the block's own answers files,
        `<prefix>_<answers>_answers` (`_block_answers`): `<block>_<pdk>`.
      pdk: The process.
      check: The check's key.

    Returns:
      A struct of `answers`, the check's own set's file (`answers` of its
      traits), the block's where that set reads the estimates that the
      pool's planning reads, the PDK's otherwise, or None for a check that
      reads none; and `pool_answers`, the block's file of the pool's
      programs, or None for the electromigration check, whose own holds
      the limits.
    """
    traits = _POOL_CHECKS[check]
    answers = None
    if traits.answers:
        planned = ANSWERS[traits.answers].planned
        answers = ":%s_%s_answers" % (prefix, traits.answers) if planned else Label("//ledare/pdk:%s_%s_answers" % (pdk, traits.answers))
    return struct(
        answers = answers,
        pool_answers = None if traits.plans else ":%s_pool_answers" % prefix,
    )

def _pool_check(name, check, block, layout, runner, readings, answers = None, pool_answers = None, descriptor = None, signoff = None):
    """A check of `_POOL_CHECKS`: its report, its test's arguments and its test.

    Args:
      name: The test, `<block>_<pdk>_<check>`, beside its `_report` and its
        `_arguments`.
      check: The check's key.
      block: The block's `name`, which returns its LedareBlockInfo.
      layout: The block's `name_<pdk>_layout`.
      runner: The check's program.
      readings: The pools' readings, `name_<pdk>_electromigration_readings`.
      answers: The PDK's answers file of the check's set of readers, or
        None for a check that reads none.
      pool_answers: The PDK's answers file of the pool's programs, as the
        block takes the estimates that the pool's planning reads, or None
        for the electromigration check, whose own holds the limits.
      descriptor: The PDK's compiled descriptor, of a check whose program
        is Rust's, or None.
      signoff: The PDK's compiled sign-off file, of such a check that loads
        it, or None.
    """
    private = ["//visibility:private"]
    _pool_report(
        name = name + "_report",
        testonly = True,
        answers = answers,
        pool_answers = pool_answers,
        block = block,
        check = check,
        descriptor = descriptor,
        signoff = signoff,
        layout = layout,
        readings = readings,
        runner = runner,
        tags = ["manual"],
        visibility = private,
    )
    _pool_arguments(
        name = name + "_arguments",
        testonly = True,
        block = block,
        check = check,
        layout = layout,
        report = ":" + name + "_report",
        tags = ["manual"],
        visibility = private,
    )
    _layout_check_test(
        check,
        name = name,
        size = "small",
        args = ["@$(rlocationpath :" + name + "_arguments)"],
        data = [":" + name + "_arguments"],
    )

# The checks that the sign-off checks' action runs, which the sign-off test
# reads: the hazards of the catalogue that Ledare's checks answer from the
# drawn cell and the circuit (ledare/signoff/program).
_SIGNOFF_CHECKS = [
    "tap_distance",
    "well_bias",
    "tap_contacts",
    "contact_coverage",
    "redundant_cuts",
    "matched_cuts",
    "device_sizes",
    "mos_capacitor_area",
    "speed_critical_fanout",
    "butted_taps",
    "source_tap_distance",
    "guard_rings",
    "u_shaped_diffusion",
    "routing_over_resistors",
]

def _estimates_taken(info, pdk, reader):
    """What a check's test reads of what the block takes of the estimates.

    Of Ledare's estimates of its figures on `pdk` that `reader`'s program
    reads (`ESTIMATE_READERS` in listing.bzl): the estimates that the block
    declines and those that it gives its own figures for, with why, and
    those figures; none of a check that reads none. Its action gets none of
    them: it measured against every estimate (decisions/signoff.md, "A
    check's action measures, and its test judges by what the block
    lists").
    """
    if reader not in ESTIMATE_READERS:
        return []
    reads = ESTIMATE_READERS[reader]
    return (estimate_reason_arguments(info.declined_estimates, info.estimate_overrides, [pdk], reads = reads) +
            estimate_figure_arguments(info.estimate_overrides, [pdk], reads = reads))

def _signoff_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk = layout_process(ctx.label, info, layout)
    report = ctx.file.report
    listed = _listed_arguments(ctx, info, pdk, _SIGNOFF_CHECKS)
    out = _arguments_file(ctx, [
        "signoff",
        "--report=" + _rlocationpath(ctx, report),
    ] + listed.args + _estimates_taken(info, pdk, "signoff"))
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report] + listed.files),
    )]

# The sign-off test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see the tests' answers program,
# ledare/signoff/answers_tests): the report of the sign-off checks' action, and the target's extracted
# exceptions for the checks that it runs on the process, from its
# LedareBlockInfo. With the report and extracted exceptions in its runfiles.
# The layout (`layout`) gives the process.
_signoff_arguments = rule(
    implementation = _signoff_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The layout's `name_<pdk>_signoff_report`.
        "report": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    },
)

def _mismatch_estimate_files(pdk):
    """The files of Ledare's estimates of a mismatch on `pdk`, by label.

    Each the part of its estimate that programs read, in the estimates'
    names' order, which the symmetry check's Rust programs are given
    (`--estimate`), as they carry no PDK's files, and whose figures the
    units of a group of resistors or capacitors deal as the block takes
    them."""
    return [
        Label("//ledare/pdk:%s_%s_read_binpb" % (pdk, estimate))
        for estimate in estimates_of(pdk, "mismatch")
    ]

def _layout_checks(name, block, pdk):
    """The sign-off, symmetry and matching checks of a layout, and the pool's.

    The pool's checks are the electromigration check and those that read
    its pool beside it (`_POOL_CHECKS`).

    Each check of a block's layout on `pdk` is a build action that writes
    its report whether or not the layout passes, and a test that reads it
    and judges it by what the block lists (decisions/signoff.md,
    "Every check of a layout is a build action that writes its report,
    ..."). Rules build the symmetry and the electromigration checks'
    simulations, every check's report and every test's arguments from the
    block's LedareBlockInfo and the layout's LedareLayoutInfo, at analysis
    time; what is chosen when BUILD files load is stated here: the targets'
    names and the programs' dependencies (the PDK that each imports). The
    tests only read their reports, so they are small. See `ledare_block`
    for each test.

    Args:
      name: The targets' prefix, `<block>_<pdk>`, as `_layout_targets`'s,
        which makes the layout and its extraction.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      pdk: The process, one of the block's.
    """

    # Private to the package, as the layout's targets are (`_layout_targets`).
    private = ["//visibility:private"]
    layout = ":" + name + "_layout"
    extraction = ":" + name + "_extraction"

    # The hazards of the PDK's catalogue that Ledare's checks answer from the
    # cells and the circuit that the layout action drew, the tap distance and
    # the well bias; see ledare/signoff. Its program is Ledare's,
    # the same for every block, as DRC's is.
    signoff = name + "_signoff"
    layout_signoff(
        name = signoff + "_report",
        testonly = True,
        answers = Label("//ledare/pdk:%s_signoff_answers" % pdk),
        layout = layout,
        report = signoff + "_report.binpb",
        tags = ["manual"],
        visibility = private,
    )
    _signoff_arguments(
        name = signoff + "_arguments",
        testonly = True,
        block = block,
        layout = layout,
        report = ":" + signoff + "_report",
        tags = ["manual"],
        visibility = private,
    )

    # The tests' answers program, which reads the PDK's descriptor and
    # sign-off file by its name, as pdk.py and signoff.py read them.
    _layout_check_test(
        "signoff",
        name = signoff,
        size = "small",
        args = ["@$(rlocationpath :" + signoff + "_arguments)"],
        data = [
            ":" + signoff + "_arguments",
            Label("//ledare/pdk:" + pdk + "_descriptor_binpb"),
            Label("//ledare/pdk:" + pdk + "_signoff_binpb"),
        ],
    )

    # The PDK's files that sign-off's Rust programs, the symmetry check's and
    # the pools' planners and readings' programs, are given, as they carry
    # none: its descriptor, and the coefficients of its estimates of each
    # finger's stress (`SIGNOFF_PDK_ATTRS`).
    descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk)
    stress = _stress_coefficient_files(pdk)

    # The mirror images of nets must have the same parasitics, and the
    # members of matched groups what their levels ask for; see
    # ledare/signoff/symmetry/mirror.py. The pool's planner, the readings'
    # program and the report's are three programs, each one for every
    # block and PDK, in Rust, which carry none of the block's code
    # (proposals/done/measurement_api.md, step 7): the pool runs the planner, the
    # readings and the report the others. The pool and the readings are
    # given the PDK's files and its estimates of a mismatch
    # (`SYMMETRY_ATTRS`).
    symmetry = name + "_symmetry"
    calibrated = dict(
        descriptor = descriptor,
        estimates = _mismatch_estimate_files(pdk),
        stress = stress,
    )
    pool = symmetry + "_simulations"
    symmetry_simulations(
        name = pool,
        testonly = True,
        block = block,
        layout = layout,
        extraction = extraction,
        models = Label("//ledare/pdk:" + pdk + "_models"),
        mismatch_models = Label("//ledare/pdk:" + pdk + "_mismatch_models"),
        tags = ["manual"],
        visibility = private,
        **calibrated
    )
    _symmetry_readings(
        name = symmetry + "_readings",
        testonly = True,
        block = block,
        layout = layout,
        extraction = extraction,
        simulations = ":" + pool,
        tags = ["manual"],
        visibility = private,
        **calibrated
    )

    # The readings as their action writes them, for the framework's tests
    # that hold them to the recorded bytes of the Python's
    # (framework_tests/private/python_baselines.py).
    native.alias(
        name = symmetry + "_readings_baseline",
        testonly = True,
        actual = ":" + symmetry + "_readings",
        tags = ["manual"],
        visibility = [Label("//framework_tests/private:__pkg__")],
    )
    _symmetry_report(
        name = symmetry + "_report",
        testonly = True,
        layout = layout,
        descriptor = descriptor,
        readings = ":" + symmetry + "_readings",
        runner = Label("//ledare/signoff/symmetry:symmetry_report"),
        tags = ["manual"],
        visibility = private,
    )
    _symmetry_arguments(
        name = symmetry + "_arguments",
        testonly = True,
        block = block,
        pdk = pdk,
        report = ":" + symmetry + "_report",
        tags = ["manual"],
        visibility = private,
    )
    _layout_check_test(
        "symmetry",
        name = symmetry,
        size = "small",
        args = ["@$(rlocationpath :" + symmetry + "_arguments)"],
        data = [":" + symmetry + "_arguments"],
    )

    # How well the matched groups match, measured from the cells that the
    # layout action drew, as the golden test reads them; see
    # ledare/signoff/matching/report.rs. The blocks that the block depends on,
    # each with the parameters that its own test checks it at, say which
    # placed cells' shortfalls are their own tests'; the check reads the
    # cells that their layout actions drew, to compare them with those
    # placed.
    _matching_check(
        name = name + "_matching",
        block = block,
        pdk = pdk,
        drawn = layout,
    )

    # The checks that read the electromigration check's pool, that check
    # among them (`_POOL_CHECKS`), each a program of its own: the current in
    # the layout's wires and cuts at the block's DC states and over its
    # activities' periods, at every MOSFET corner with every passive corner
    # and its use's supplies, against the PDK's limits at its use's
    # temperature, from the cells that the layout action drew (see
    # ledare/signoff/electromigration), whose planner, a program of its
    # own, plans the pool, as the symmetry check's does its own; and,
    # reading the pool beside it,
    # the voltages across each device's terminals against the PDK's figures
    # (ledare/signoff/voltages/voltages.rs), each resistor's current per um
    # of its width (signoff/resistor_currents/resistor_currents.rs),
    # against the PDK's figure and the
    # current that it prefers, each run of poly's current per um of its
    # width and its width where its DC drop is critical
    # (signoff/poly_currents/poly_currents.py),
    # every well on a net above a voltage under its marker
    # (signoff/high_voltage_wells/high_voltage_wells.rs), each MOSFET at
    # its least length against
    # hot carriers' figures (signoff/hot_carriers/hot_carriers.rs), and
    # each diode's forward
    # bias against its junction's figure
    # (signoff/diode_bias/diode_bias.rs). Of the block's
    # programs, those that read the PDK's answers in its sign-off file alone
    # load it (decisions/pdks_and_tools.md, "A sign-off answer is in a file
    # that only its readers load, ...").
    pool = name + "_electromigration_simulations"
    readings = name + "_electromigration_readings"

    # The PDK's answers files of the pool's programs and of the
    # electromigration check's report, of the estimates that the pool's
    # planning reads as the block takes them (`_planned_answers`).
    for answers in ("pool", "electromigration"):
        _block_answers(name + "_" + answers + "_answers", block, pdk, answers)

    for check, traits in _POOL_CHECKS.items():
        target = name + "_" + check

        # The report's program: a Rust program is the check's own, one for
        # every block and PDK, which the report runs; of another, a binary
        # of its library, `<target>_tool`, which carries none of the block's
        # code, as the report reads its readings (`_pool_readings`).
        tool = target + "_tool"
        rust = getattr(traits, "binary", None)
        if not rust:
            program = traits.program.same_package_label(traits.program.name + "_run")
            py_binary(
                python_version = PYTHON_VERSION,
                name = tool,
                testonly = True,
                main_module = _library_module(program),
                deps = [
                    program,
                    Label("//ledare/pdk:" + pdk + "_descriptor"),
                ] + ([Label("//ledare/pdk:" + pdk + "_signoff")] if traits.signoff else []) + _stress_coefficients(pdk),
                tags = ["manual"],
                visibility = private,
            )
        if traits.plans:
            # Planned by the check's planner, a Rust program apart from its
            # report's, one for every block and PDK
            # (`electromigration_simulations`).
            electromigration_simulations(
                name = pool,
                testonly = True,
                answers = ":%s_pool_answers" % name,
                block = block,
                descriptor = descriptor,
                layout = layout,
                models = Label("//ledare/pdk:" + pdk + "_models"),
                mismatch_models = Label("//ledare/pdk:" + pdk + "_mismatch_models"),
                stress = stress,
                tags = ["manual"],
                visibility = private,
            )

            # What each check that reads the pool reads of it and of the
            # block's spec, one file for each (`_pool_readings`), by the
            # readings' Rust program, one for every block and PDK.
            _pool_readings(
                name = readings,
                testonly = True,
                block = block,
                channels = ":%s_hot_carriers_simulations" % name,
                descriptor = descriptor,
                layout = layout,
                pool_answers = ":%s_pool_answers" % name,
                prefix = name,
                schematic_circuit = ":%s_schematic_circuit" % name,
                simulations = ":" + pool,
                stress = stress,
                tags = ["manual"],
                visibility = private,
            )

            # The pool's readings as its actions write them, for the
            # framework's tests that hold them to the recorded bytes of the
            # Python's (framework_tests/private/python_baselines.py), apart
            # from `_pool_inputs`, which builds none of them.
            native.alias(
                name = readings + "_baseline",
                testonly = True,
                actual = ":" + readings,
                tags = ["manual"],
                visibility = [Label("//framework_tests/private:__pkg__")],
            )

            # What the pools are given, for the framework's tests that pin
            # the programs that run them in process (`_pool_inputs`).
            _pool_inputs(
                name = name + "_pool_inputs",
                testonly = True,
                block = block,
                extraction = extraction,
                layout = layout,
                pool_answers = ":%s_pool_answers" % name,
                tags = ["manual"],
                visibility = [Label("//framework_tests/private:__pkg__")],
            )
        if getattr(traits, "channels", False):
            # Its own pool of channels, which the pool's readings read
            # (`_pool_readings`).
            channel_simulations(
                name = target + "_simulations",
                testonly = True,
                answers = ":%s_pool_answers" % name,
                block = block,
                descriptor = descriptor,
                layout = layout,
                models = Label("//ledare/pdk:" + pdk + "_models"),
                mismatch_models = Label("//ledare/pdk:" + pdk + "_mismatch_models"),
                stress = stress,
                tags = ["manual"],
                visibility = private,
            )
        chosen = _pool_check_answers(name, pdk, check)
        _pool_check(
            target,
            check,
            block,
            layout,
            rust or ":" + tool,
            ":" + readings,
            answers = chosen.answers,
            pool_answers = chosen.pool_answers,
            descriptor = descriptor if rust else None,
            signoff = Label("//ledare/pdk:%s_signoff_binpb" % pdk) if rust and traits.signoff else None,
        )

def _drawn_golden_arguments(ctx, info):
    """The arguments of a block's own golden test, which reads its layouts.

    Each of `ctx.attr.layouts` is the block's `name_<pdk>_layout` on one of
    `ctx.attr.processes`, in their order, whose Drawing, cells and circuit
    the test reads rather than drawing the layout itself.
    """
    if ctx.attr.changes:
        fail("%s: a golden test that reads the block's layouts (`layouts`) draws nothing, so it takes no `changes`" % ctx.label)
    if not info:
        fail("%s: %s is no block's `name`, which would return LedareBlockInfo, whose layouts a golden test reads" % (ctx.label, ctx.attr.block.label))
    check_layout(info)
    layouts = [layout[LedareLayoutInfo] for layout in ctx.attr.layouts]
    drawn = [layout_process(ctx.label, info, layout) for layout in layouts]
    if drawn != list(ctx.attr.processes) or sorted(drawn) != sorted(info.processes):
        fail("%s: %s has parameters on %s, but the golden test reads its layouts on %s, for %s" % (
            ctx.label,
            info.block,
            ", ".join(info.processes),
            ", ".join(drawn),
            ", ".join(ctx.attr.processes),
        ))
    args = []
    files = []
    for layout in layouts:
        for flag, file in (("--drawing", layout.drawing), ("--cells", layout.cells), ("--circuit", layout.circuit)):
            args.append("%s=%s=%s" % (flag, layout.pdk, _rlocationpath(ctx, file)))
            files.append(file)
    return struct(args = args, files = files)

def _golden_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo] if LedareBlockInfo in ctx.attr.block else None
    golden = [ctx.file.golden] if ctx.file.golden else []
    golden_args = ["--golden=" + _rlocationpath(ctx, file) for file in golden]
    if ctx.file.golden_spdx:
        golden.append(ctx.file.golden_spdx)
        golden_args.append("--spdx-header=" + _rlocationpath(ctx, ctx.file.golden_spdx))
    if ctx.attr.layouts:
        drawn = _drawn_golden_arguments(ctx, info)
        out = _arguments_file(ctx, [
            "--source=" + ctx.attr.source,
            "--target=" + ctx.attr.target,
        ] + drawn.args + golden_args)
        return [DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = [out] + drawn.files + golden),
        )]
    if not info:
        fail("%s: %s is no block's `name`, which would return LedareBlockInfo, whose layout and parameters a golden test draws" % (
            ctx.label,
            ctx.attr.block.label,
        ))
    if sorted(ctx.attr.processes) != sorted(info.processes):
        fail("%s: %s has parameters on %s, not on %s" % (
            ctx.label,
            info.block,
            ", ".join(info.processes),
            ", ".join(ctx.attr.processes),
        ))
    files = {pdk: info.parameters_files[pdk] for pdk in ctx.attr.processes}
    check_layout(info)
    rlocation = lambda file: _rlocationpath(ctx, file)
    own = _drawer_reference(info, rlocation)
    placed = _child_layout_arguments(info.children, rlocation)
    out = _arguments_file(ctx, [
        "--layout=" + own.reference,
        "--source=" + ctx.attr.source,
        "--target=" + ctx.attr.target,
    ] + [
        "--parameters-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in files.items()
    ] + ["--changes=" + change for change in ctx.attr.changes] + placed.args + golden_args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files.values() + golden + own.files + placed.files).merge_all(own.runfiles + placed.runfiles),
    )]

# A golden test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see
# ledare/layout/block_golden.py and ledare/layout/golden/block_golden.rs):
# of a block's own golden, the Drawing,
# cells and circuit that its layout action wrote on each process, from the
# layouts' LedareLayoutInfo; of another, the layout and the
# parameters on each process, from `block`'s LedareBlockInfo, and the
# changes. And the golden file and the test's label. With the files in its
# runfiles.
_golden_arguments = rule(
    implementation = _golden_arguments_impl,
    attrs = {
        # A block's or a variant's `name` (`name_library` for an
        # unfinished block, or for one without a spec).
        "block": attr.label(mandatory = True),
        "changes": attr.string_list(),
        # The golden file, if it exists yet.
        "golden": attr.label(allow_single_file = True),
        "golden_spdx": attr.label(allow_single_file = True),
        # The block's layouts, its `name_<pdk>_layout` on each of
        # `processes`, in their order, whose files the test reads rather
        # than drawing the layout: a block's own golden test. Not with
        # `changes`.
        "layouts": attr.label_list(providers = [LedareLayoutInfo]),
        # The processes of the block's parameters, all of them, in the
        # order of the arguments.
        "processes": attr.string_list(mandatory = True),
        # The golden file's path in the workspace, which --update writes.
        "source": attr.string(mandatory = True),
        # The test's label, which the golden file names.
        "target": attr.string(mandatory = True),
    },
)

def layout_golden_test(
        name,
        block,
        processes,
        golden = None,
        changes = [],
        size = "small",
        shard_count = 1,
        golden_spdx = None):
    """A golden test of what a block's layout draws, in its process.

    The test draws the layout from the block's parameters on each process,
    or, given `changes`, the variants that they make of the parameters'
    `ledare.MosfetSize` fields instead, and checks the drawings' hashes
    against the golden file and the fingers recognised in each layout
    against the schematic (ledare/layout/block_golden.py). Its arguments
    come from a rule, `name_arguments`, which reads the layout and
    the parameters from the block's LedareBlockInfo. `bazel run` it with
    `-- --update` to write the file; `bazel run
    //ledare/layout:golden_update` finds it by its tag, `layout_golden`,
    and updates it with the others. framework_tests makes one of the
    size variants of a block's or a variant's layout, which no layout
    action draws. `ledare_block` makes a block's own, `name_layout_golden`,
    which reads what the block's layout actions drew rather than drawing it
    again (`_block_golden_test`). See "Changing what layout code draws" in
    docs/layout.md.

    Args:
      name: the test.
      block: the block's or the variant's `name`, e.g. "//blocks/ota" or
        "//blocks/strongarm:strongarm_four_tracks", whose
        LedareBlockInfo gives the layout and the parameters on
        each process.
      processes: the block's processes, all of them, on which the test
        draws the block's parameters, in this order; the test depends on
        their PDKs' descriptors.
      golden: the golden file's path in this package (default
        name.txtpb); may include a subdirectory. It may not exist yet:
        the test then says how to write it.
      changes: the changes to the sizes whose variants the test draws in
        place of the parameters, names in CHANGES in block_golden.py (e.g.
        "fingers+1"); by default none, and the test draws the parameters.
      size: the test's size (default small).
      shard_count: shards that the entries are spread over, round-robin,
        before they are drawn (default 1).
      golden_spdx: Optional label of a `golden_spdx_header` target whose
        notice is written into the golden file.
    """
    package = native.package_name()
    golden_file = golden or name + ".txtpb"
    found = native.glob([golden_file], allow_empty = True)
    arguments = name + "_arguments"
    _golden_arguments(
        name = arguments,
        testonly = True,
        block = block,
        processes = processes,
        golden = found[0] if found else None,
        golden_spdx = golden_spdx,
        source = (package + "/" if package else "") + golden_file,
        target = "//" + package + ":" + name,
        changes = changes,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    py_test(
        python_version = PYTHON_VERSION,
        name = name,
        size = size,
        shard_count = shard_count,
        main_module = "ledare.layout.block_golden",
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        env = SINGLE_CPU_ENV,
        deps = [
            block,
            Label("//ledare/layout:block_golden"),
        ] + [
            Label("//ledare/pdk:" + pdk + "_descriptor")
            for pdk in processes
        ],
        tags = ["layout_golden"],
    )

def _block_golden_test(name, block, prefix, processes, golden, golden_spdx, size):
    """A block's own golden test, `name`, which reads its layouts.

    The block's layout action on each process, `<prefix>_<pdk>_layout`, has
    drawn the layout from its parameters there and written its Drawing,
    which gives the process's entry, and the cells and the circuit, in which
    the test recognises the fingers. The test is a Rust program's,
    //ledare/layout/golden:block_golden (block_golden.rs), which reads them
    as block_golden.py's `--drawing` half did, and takes its arguments and
    the golden tests' flags. So the test draws nothing, and needs neither the
    block's code nor a PDK, nor Python. A rule, `name_arguments`, writes
    its arguments from the layouts' LedareLayoutInfo. It is tagged
    `layout_golden`, as `layout_golden_test` tags the others, for
    `golden_update`.

    Args:
      name: The test, `<block>_layout_golden`.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      prefix: The prefix of the layouts' targets, the block's name.
      processes: The block's processes, in the order of its entries.
      golden: The golden file's path in the package.
      golden_spdx: The optional label of its SPDX notice.
      size: The test's size.
    """
    package = native.package_name()
    found = native.glob([golden], allow_empty = True)
    arguments = name + "_arguments"
    _golden_arguments(
        name = arguments,
        testonly = True,
        block = block,
        processes = processes,
        layouts = [":%s_%s_layout" % (prefix, pdk) for pdk in processes],
        golden = found[0] if found else None,
        golden_spdx = golden_spdx,
        source = (package + "/" if package else "") + golden,
        target = "//" + package + ":" + name,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    _reading_test(
        name = name,
        size = size,
        program = Label("//ledare/layout/golden:block_golden"),
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        tags = ["layout_golden", "ledare_check_layout_golden"],
    )

def _sweep_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    files = info.parameters_files.values() + info.requirements_files.values()

    # A spec of data's whole file, as the sweep runs its tests, which no
    # other program that imports its class reads (`spec_file`).
    spec = info.spec
    if info.spec_data:
        spec = _DATA_SPEC_MODULE + ":" + _rlocationpath(ctx, info.spec_data.file)
        files = files + [info.spec_data.file]
    files.append(info.generator)
    args = [
        "--block=" + info.block,
        "--generator=" + _rlocationpath(ctx, info.generator),
        "--spec=" + spec,
    ] + (["--process=" + info.process] if info.process else []) + [
        "--parameters-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in info.parameters_files.items()
    ] + [
        "--requirements-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in info.requirements_files.items()
    ]

    # Ledare's estimates that the block declines, and its own figures in
    # place of others', on each process, which its variants' samples deal
    # as its spec checks' there do: what those get, their names and
    # values, never their reasons.
    args += sweep_estimate_arguments(info.declined_estimates, info.estimate_overrides, info.processes)

    # The block's own figures for its devices' transients, by which its
    # `volts` column counts the voltages as its voltage test holds them
    # (decided by the user on commit ca077a802), with why, as the test gets them.
    for pdk in info.processes:
        tf_file = info.transient_figures_files.get(pdk)
        if tf_file:
            args.append("--transient-figures=%s|%s" % (pdk, _rlocationpath(ctx, tf_file)))
            files.append(tf_file)

    # The children on each process, and whose code each other block that
    # the block depends on is, from which the sweep finds the cells that a
    # variant places that no target declares, as the children test does.
    for pdk in info.processes:
        passed = _child_arguments(info.children, pdk, lambda file: _rlocationpath(ctx, file), prefix = pdk + "=")
        args += passed.args
        files += passed.files
    others = _other_arguments(ctx.attr.block, lambda file: _rlocationpath(ctx, file))
    args += others.args
    files += others.files

    # The layouts of the block's children's targets, and theirs, which draw
    # the cells of the blocks that a variant places, in the sweep's process,
    # at the variant's parameters, which no target need declare.
    extra_runfiles = []
    if info.layout:
        placed = _child_layout_arguments(info.children, lambda file: _rlocationpath(ctx, file))
        args += placed.args
        files += placed.files
        extra_runfiles += placed.runfiles
    tools = [ctx.attr.magic, ctx.attr.netgen, ctx.attr.klayout]
    if any(tools):
        # The macro gives them to a block that it knows has a layout.
        check_layout(info)
        if not all(tools):
            fail("%s: a sweep that checks a layout needs Magic, netgen and KLayout" % ctx.label)
    elif info.layout:
        fail("%s: %s has a layout, but its sweep isn't given the tools that check a layout" % (ctx.label, info.block))
    tools = [tool[DefaultInfo] for tool in tools if tool]
    if info.layout:
        executables = [tool.files_to_run.executable for tool in tools]
        own = _drawer_reference(info, lambda file: _rlocationpath(ctx, file))
        files += own.files
        extra_runfiles += own.runfiles
        args += ["--layout=" + own.reference] + [
            "--%s=%s" % (flag, _rlocationpath(ctx, executable))
            for flag, executable in zip(("magic", "netgen", "klayout"), executables)
        ]
        files += executables

        # The checks that read the electromigration check's pool beside it,
        # whose function of what they measure from the sweep calls, as their
        # actions' command lines do, and counts in its `volts` column
        # (`_SWEPT_POOL_CHECKS`).
        args += [
            "--pool-check=" + _pool_check_argument(check, traits)
            for check, traits in _SWEPT_POOL_CHECKS.items()
        ]
    out = _arguments_file(ctx, args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files).merge_all([tool.default_runfiles for tool in tools] + extra_runfiles),
    )]

# The sweep's arguments, a file of them, one a line, which it reads (`@` and
# its path in the runfiles; see ledare/sweep/sweep.py): the block's label,
# generator, spec, the gradients' module that a spec of data's checks are
# given, and layout, its parameters and requirements on
# each process, what it takes of Ledare's estimates, without why, and its
# children on each process, from its LedareBlockInfo; the
# label, declared generator and source modules of each other block that it
# depends on, which the `_depended_on` aspect gathers, as for the children
# test; and with a layout, the tools that check it and the checks that read
# the electromigration check's pool beside it, each by its key, by which
# the tests' program counts its report's shortfalls, its program's main
# module and whether it reads the cells. With the files in its runfiles. The macro
# gives the tools only to a block with a layout, which it knows when BUILD
# files load, so that a sweep without a layout doesn't depend on them.
_sweep_arguments = rule(
    implementation = _sweep_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
        "klayout": attr.label(executable = True, cfg = "target"),
        "magic": attr.label(executable = True, cfg = "target"),
        "netgen": attr.label(executable = True, cfg = "target"),
    },
)

# The tools that a sweep of a block with a layout runs.
_SWEEP_TOOLS = {
    "klayout": Label("//third_party/klayout:strmrun"),
    "magic": Label("//third_party/magic"),
    "netgen": Label("//tools/netgen"),
}

def _children_arguments_impl(ctx):
    pdk = ctx.attr.pdk
    target = ctx.attr.block
    info = target[LedareBlockInfo]
    check_process(info, pdk)
    files = [info.parameters_files[pdk]]
    args = [
        "--block=" + info.block,
        "--generator=" + _rlocationpath(ctx, info.generator),
        "--pdk=" + pdk,
        "--parameters-file=" + _rlocationpath(ctx, files[0]),
    ]
    files.append(info.generator)

    # A block without a spec has no benches. A spec of data's class is its
    # hooks' file, which the test imports from its runfiles.
    if info.spec:
        files.append(info.requirements_files[pdk])
        args += [
            "--spec=" + info.spec,
            "--requirements-file=" + _rlocationpath(ctx, info.requirements_files[pdk]),
        ]
        if info.spec_file:
            files.append(info.spec_file)

    # A layoutless parent has no electromigration check, which exempts its
    # children from `cooler`, as an `electromigration` opt-out in its
    # exceptions file does.
    if not info.layout:
        args.append("--no-layout")
    parent_exempt = not info.layout or not info.spec
    listed_args = []
    listed_files = []
    if not parent_exempt:
        if info.electromigration_opt_out:
            listed_args.append("--listed=electromigration|" + _rlocationpath(ctx, info.electromigration_opt_out))
            listed_files.append(info.electromigration_opt_out)
        seen_children = {}
        for child in [found.info for found in info.children.values()]:
            if child.block in seen_children:
                continue
            seen_children[child.block] = True
            if child.electromigration_opt_out:
                listed_args.append("--listed-child=%s|electromigration|%s" % (child.block, _rlocationpath(ctx, child.electromigration_opt_out)))
                listed_files.append(child.electromigration_opt_out)
    passed = _child_arguments(info.children, pdk, lambda file: _rlocationpath(ctx, file), uses = True, cooler_exempt = parent_exempt)
    others = _other_arguments(target, lambda file: _rlocationpath(ctx, file))
    out = _arguments_file(ctx, args + listed_args + passed.args + others.args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files + listed_files + passed.files + others.files),
    )]

# The children test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see ledare/children.py): the
# block's label, generator and parameters on the process, its spec and
# requirements there, if it has a spec, why it has no electromigration
# check, if it has none, and its children with their uses, from its
# LedareBlockInfo; and the label, declared generator and source modules of
# each other block that it depends on, which the `_depended_on` aspect
# gathers. With the files in its runfiles.
_children_arguments = rule(
    implementation = _children_arguments_impl,
    attrs = {
        # The block's `name` (`name_library` for an unfinished
        # block, or for one without a spec).
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo], aspects = [_depended_on]),
        "pdk": attr.string(mandatory = True),
    },
)

def _children_test(name, block, pdk, spec_libraries = []):
    """The children test of a block on `pdk`, `name`, and its arguments.

    A rule writes the test's arguments from the LedareBlockInfo of the
    block and of the blocks that it depends on. The test depends on the
    block, whose code imports the children's and theirs, and on the PDK's
    descriptor, from which it builds the schematic and the benches, which
    it doesn't simulate.

    Args:
      name: The test, `<block>_<pdk>_children`.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec).
      pdk: The process, one of the block's and every child's.
      spec_libraries: The block's `_block_libraries` of its spec, which the
        test imports as its spec's class, where it has a spec, and of its
        children's, which it imports as their specs' classes.
    """
    arguments = name + "_arguments"
    _children_arguments(
        name = arguments,
        testonly = True,
        block = block,
        pdk = pdk,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    _check_test(
        "children",
        name = name,
        size = "small",
        main_module = "ledare.children_run",
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        deps = [
            block,
            Label("//ledare:children_run"),
            Label("//ledare/pdk:" + pdk + "_descriptor"),
        ] + spec_libraries,
    )

def _block_checks(
        name,
        block,
        schematic,
        processes,
        layout,
        golden,
        golden_spdx,
        size,
        shard_count,
        visibility,
        unfinished = [],
        exceptions = None,
        cells_visibility = None,
        layout_files = [],
        spec = True,
        measurement_types = None,
        unsimulated = {},
        declined_estimates = {},
        estimate_overrides = {},
        drawn_schematic = False,
        raw_parameters_files = {},
        raw_requirements_files = {}):
    """Every check of a block, its sweep and its parameters library.

    And its parameters in binary and its circuit from its schematic alone,
    for programs outside Python, which no check reads. Each is made from
    the block's target, `block`. Rules build each check's actions, and the
    library's module, from the block's LedareBlockInfo, and the layout's
    checks from the layout's LedareLayoutInfo, at analysis
    time, so the block's target is all that they need of it, in any
    package. What is chosen when BUILD files load is given here: the
    targets' names, the block's processes and whether it has a layout,
    which decide which targets exist, the tests' sizes, and what the block
    lists that marks it unfinished, which its GDS fails to build with. See
    `ledare_block` for each target.

    Args:
      name: The targets' prefix, the block's name.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      schematic: The block's code without its layout's, `name_schematic`
        (`name_library_schematic`), which the programs that draw nothing
        depend on.
      processes: The block's processes.
      layout: Whether the block has a layout, which decides
        whether the layout's targets, and those of the spec after it,
        exist. A block's BUILD file states it (`layout`); a variant in
        another package can't read it there, so a variant's states it of
        its block (`has_layout`), which the variant's parameters and
        requirements check against the block's LedareBlockInfo.
      golden: Optional golden file path in the package, or None to omit
        `name_layout_golden`.
      golden_spdx: The optional label of its SPDX notice.
      size: The size of the layout's golden test, as `ledare_block`'s
        `size` says.
      shard_count: The spec checks' shards, each an action.
      unfinished: Processes declared unfinished via `exceptions`, which
        its GDS there fails to build naming `exceptions`.
      exceptions: The target's `exceptions` file label, or None.
      visibility: The parameters library's: the block's, or for a block
        that isn't finished, `name_library`'s.
      cells_visibility: `name_cells`'s, the block's `name`'s, which the
        blocks that may name it as a child see.
      layout_files: The short path of the block's stick diagram or
        procedural layout (`layout`), which `name_check_imports_test` holds
        the programs of its checks to carry none of, nor what draws; none
        for a variant, which can't know its block's.
      spec: Whether the block has a spec, without which it has no spec
        checks and no sweep.
      measurement_types: The block's `name_measurement_types`, the
        libraries of its spec of data's measurement types, which its sweep
        runs in its process; with `spec`.
      unsimulated: What the block's spec checks leave out, and why, which
        its qualification table says, and which its GDS fails to build
        with.
      declined_estimates: Ledare's estimates that the block declines, with
        why, which its qualification table says, as the reports don't.
      estimate_overrides: The block's own figures in place of Ledare's
        estimates, by process, with why, as `declined_estimates`.
      drawn_schematic: Whether the block is known at load time to have a drawn
        `.schi` schematic (true for `.schi` `ledare_block`s; false for scripts
        and `ledare_variant`s, which detect a drawn scene from
        `_SchematicCircuitInfo` at analysis time).
      raw_parameters_files: Dict from PDK name to the target's own raw
        `parameters_files` `.txtpb` label, if any, compiled to
        `<name>_<pdk>_parameters_file_binary` for `_parameters_view`.
      raw_requirements_files: Dict from PDK name to the target's own raw
        `requirements_files` `.txtpb` label, if any, compiled to
        `<name>_<pdk>_requirements_file_binary` for `_parameters_view`.
    """

    _package_check_suites()

    # Its cells on each process, for the blocks that place it. Manual: the
    # GDS of a block that no other may use fails to build, and only a
    # parent's `name` needs it.
    _block_cells(
        name = name + "_cells",
        block = block,
        gds = [":%s_%s_gds" % (name, pdk) for pdk in processes] if layout else [],
        tags = ["manual"],
        visibility = cells_visibility,
    )

    # Its circuits from its schematic on each process, for the blocks whose
    # schematic files place it.
    _block_circuits(
        name = name + "_schematic_circuits",
        block = block,
        circuits = [":%s_%s_schematic_circuit" % (name, pdk) for pdk in processes],
        visibility = cells_visibility,
    )

    # Its schematic view inputs on each process (and its children's,
    # transitively), for hierarchical inspection in parents' schematic views.
    _block_schematic_views(
        name = name + "_schematic_views",
        block = block,
        circuits = [":%s_%s_schematic_circuit" % (name, pdk) for pdk in processes],
        visibility = cells_visibility,
    )

    # Of a block with a spec, the libraries of its spec of data that the
    # programs that read it depend on, apart from its code
    # (`_block_libraries`).
    spec_libraries = []
    process_libraries = []
    if spec:
        _block_libraries(
            name = name + "_spec_libraries",
            block = block,
            which = "spec",
            visibility = ["//visibility:private"],
        )
        _block_libraries(
            name = name + "_process_library",
            block = block,
            which = "process",
            visibility = ["//visibility:private"],
        )
        spec_libraries = [":" + name + "_spec_libraries"]
        process_libraries = [":" + name + "_process_library"]

    # What its children test imports of its children's specs of data, with
    # or without a spec of its own.
    _block_libraries(
        name = name + "_children_libraries",
        block = block,
        which = "children",
        testonly = True,
        visibility = ["//visibility:private"],
    )

    # Its parameters and requirements on each process, for the tests and
    # binaries that read them.
    _parameters_library(
        name = name + "_parameters",
        block = block,
        source = "//%s:%s" % (native.package_name(), name),
        visibility = visibility,
        spec_libraries = spec_libraries,
    )

    # Its description, its generator file and its built parameters and
    # requirements on each process, which a test or a tool reads with
    # ledare/block.py, with the block's code, whose protos' modules and
    # programs its generator needs. Testonly, as no block's code may read
    # files.
    _block_description(
        name = name + "_description_file",
        testonly = True,
        block = block,
        visibility = ["//visibility:private"],
    )
    py_library(
        name = name + "_description",
        testonly = True,
        data = [":" + name + "_description_file"],
        deps = [
            block,
            Label("//ledare:block"),
        ],
        visibility = visibility,
    )

    # Target-name aliases for `name_<pdk>_parameters_binary` and
    # `name_<pdk>_requirements_binary` (the merged targets already emit
    # deterministic `.binpb`), its circuit from its schematic alone, and its
    # views on each process.
    for pdk in processes:
        native.alias(
            name = name + "_" + pdk + "_parameters_binary",
            actual = ":" + name + "_" + pdk + "_parameters",
            visibility = visibility,
        )
        if spec:
            native.alias(
                name = name + "_" + pdk + "_requirements_binary",
                actual = ":" + name + "_" + pdk + "_requirements",
                visibility = visibility,
            )
        _schematic_circuit(
            name = name + "_" + pdk + "_schematic_circuit",
            block = block,
            pdk = pdk,
            circuit = name + "_" + pdk + "_schematic_circuit.binpb",
            images = name + "_" + pdk + "_net_images.binpb",
            parameters_binary = ":" + name + "_" + pdk + "_parameters_binary",
            pdk_descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
            visibility = visibility,
        )
        _parameters_view(
            name = name + "_" + pdk + "_parameters_view",
            block = block,
            circuit = ":" + name + "_" + pdk + "_schematic_circuit",
            parameters_binary = ":" + name + "_" + pdk + "_parameters_binary",
            pdk = pdk,
            pdk_descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
            raw_parameters_binary = ":" + name + "_" + pdk + "_parameters_file_binary" if pdk in raw_parameters_files else None,
            raw_requirements_binary = ":" + name + "_" + pdk + "_requirements_file_binary" if spec and pdk in raw_requirements_files else None,
            requirements_binary = ":" + name + "_" + pdk + "_requirements_binary" if spec else None,
            tags = ["manual"],
            visibility = visibility,
        )
        _schematic_render(
            name = name + "_" + pdk + "_schematic_render",
            block = block,
            circuit = ":" + name + "_" + pdk + "_schematic_circuit",
            tags = ["manual"],
            visibility = visibility,
        )
        _schematic_view(
            name = name + "_" + pdk + "_schematic_view",
            block = block,
            circuit = ":" + name + "_" + pdk + "_schematic_circuit",
            tags = ["manual"],
            visibility = visibility,
        )
        if spec:
            _bench_scenes(
                name = name + "_" + pdk + "_bench_scenes",
                block = block,
                circuit = ":" + name + "_" + pdk + "_schematic_circuit",
                pdk = pdk,
                visibility = visibility,
            )
            _bench_render(
                name = name + "_" + pdk + "_bench_render",
                scenes = ":" + name + "_" + pdk + "_bench_scenes",
                tags = ["manual"],
                visibility = visibility,
            )
            _bench_view(
                name = name + "_" + pdk + "_bench_view",
                block = block,
                circuit = ":" + name + "_" + pdk + "_schematic_circuit",
                data = name + "_" + pdk + "_bench_view.binpb",
                html = name + "_" + pdk + "_bench_view.html",
                parameters_binary = ":" + name + "_" + pdk + "_parameters_binary",
                pdk = pdk,
                pdk_descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
                requirements_binary = ":" + name + "_" + pdk + "_requirements_binary",
                scenes = ":" + name + "_" + pdk + "_bench_scenes",
                suffix = "_bench_view",
                summary = name + "_" + pdk + "_bench_view_summary.txt",
                tags = ["manual"],
                visibility = visibility,
            )

    if spec:
        _bench_scenes_test(
            name = name + "_bench_scenes_test",
            size = "small",
            scenes = [":%s_%s_bench_scenes" % (name, pdk) for pdk in processes],
        )

    # That the circuit's library in Rust answers its circuit from its
    # schematic on each process as the Python does, made again by its PDK's
    # classes, as it is and scrambled (ledare/circuit/parity;
    # decisions/schematics.md, "The circuit's library is Python's and
    # Rust's, ..."), whichever language wrote it.
    circuit_answers = Label("//ledare/circuit/parity:circuit_answers")
    circuit_descriptors = {
        pdk: Label("//ledare/pdk:%s_descriptor_binpb" % pdk)
        for pdk in processes
    }
    _check_test(
        "circuit_parity",
        name = name + "_circuit_parity_test",
        size = "small",
        main_module = "ledare.circuit.parity.parity",
        args = ["--circuit_answers=$(rlocationpath %s)" % circuit_answers] + [
            "--circuit=$(rlocationpath :%s_%s_schematic_circuit.binpb):$(rlocationpath %s)" % (name, pdk, circuit_descriptors[pdk])
            for pdk in processes
        ],
        data = [circuit_answers] + [
            ":%s_%s_schematic_circuit.binpb" % (name, pdk)
            for pdk in processes
        ] + circuit_descriptors.values(),
        deps = [Label("//ledare/circuit/parity")],
    )

    # The spec checks' reports, before and after layout on each process,
    # which the qualification table is of; and every check's report on each
    # process, by "<pdk>|<check>", which the sign-off table is of.
    reports = []
    signoff_reports = {}

    # The block's programs that draw, plan or simulate, or that check
    # without its PDK's sign-off file, which `name_signoff_imports_test`
    # holds to carry none of the sign-off file's messages.
    programs = []

    # The programs of its checks, which read what the layout's action drew
    # and draw nothing, and of them the spec checks' programs that build the
    # block under test (`planners`), which `name_check_imports_test` and
    # `name_planner_imports_test` hold.
    checking = []

    planners = []
    for pdk in processes:
        # The block places other blocks' modules only at its children's
        # parameters, which it names in its LedareBlockInfo; see
        # ledare/children.py.
        _children_test(
            name = name + "_" + pdk + "_children",
            block = block,
            pdk = pdk,
            spec_libraries = spec_libraries + [":" + name + "_children_libraries"],
        )

        # The layout's action, which `_layout_targets` makes below, whose
        # cells the spec checks read, before layout too.
        drawn = ":" + name + "_" + pdk + "_layout" if layout else None
        if spec:
            reports.append(_spec_check(
                name = name + "_" + pdk,
                block = block,
                schematic = schematic,
                pdk = pdk,
                shard_count = shard_count,
                layout = drawn,
                process_libraries = process_libraries,
            ))
            signoff_reports[pdk + "|spec"] = reports[-1]

            # Its results before layout as a page, beside its bench and spec;
            # of a block without a layout, its `_spec_view` too, which has no
            # results after layout to show beside them.
            _spec_view(
                name = name + "_" + pdk + "_prelayout_spec_view",
                schematic_report = ":%s_%s_report" % (name, pdk),
                schematic_simulations = ":%s_%s_simulations" % (name, pdk),
                suffix = "_prelayout_spec_view",
                layout_view = ":%s_%s_gds_view" % (name, pdk) if layout else None,
                **_view_attributes(name, block, pdk, "prelayout_spec_view")
            )
            if not layout:
                native.alias(
                    name = name + "_" + pdk + "_spec_view",
                    actual = ":%s_%s_prelayout_spec_view" % (name, pdk),
                    tags = ["manual"],
                    testonly = True,
                )
            programs.append(":%s_%s_block_under_test" % (name, pdk))
            planners.append(":%s_%s_block_under_test" % (name, pdk))
        if not layout:
            continue

        # Each check's report's program, `_tool`, or its Rust program, which
        # every block shares (`binary`).
        pooled = [
            (traits, getattr(traits, "binary", None) or ":%s_%s_%s_tool" % (name, pdk, check))
            for check, traits in _POOL_CHECKS.items()
        ]

        # And the programs of the pools' readings actions, the symmetry
        # check's and the electromigration pool's, which every check that
        # reads that pool reads.
        readers = [
            Label("//ledare/signoff/symmetry:read_rust"),
            Label("//ledare/signoff:pool_readings_rust"),
        ]

        # The symmetry check's planner and its report's program, and the
        # planners of the electromigration check's pool and of the hot
        # carrier check's, Rust programs that every block shares.
        symmetry = [Label("//ledare/signoff/symmetry:plan_rust"), Label("//ledare/signoff/symmetry:symmetry_report")]
        layout_pools = [Label("//ledare/signoff/electromigration:plan_rust"), Label("//ledare/signoff/hot_carriers:plan_rust")]
        programs += symmetry + readers + layout_pools
        programs += [program for traits, program in pooled if not traits.signoff]
        checking += symmetry + readers + layout_pools
        checking += [program for _, program in pooled]
        _layout_targets(
            name = name + "_" + pdk,
            block = block,
            pdk = pdk,
            unfinished_exceptions = exceptions if pdk in unfinished else "",
            spec = spec,
            unsimulated = sorted(unsimulated),
        )
        _layout_checks(
            name = name + "_" + pdk,
            block = block,
            pdk = pdk,
        )
        for check in _TABLE_CHECKS:
            signoff_reports[pdk + "|" + check] = ":%s_%s_%s_report" % (name, pdk, check)

        # And the circuit that the layout drew, by which the table tells the
        # blocks that a guideline that only a spec's limit holds is of.
        signoff_reports[pdk + "|circuit"] = ":%s_%s_layout" % (name, pdk)
        if spec:
            # It passes when exactly the expectations that the block lists
            # for `postlayout` on the process fall short, so it isn't tagged
            # manual, and the block's other requirements stay checked.
            reports.append(_spec_check(
                name = name + "_" + pdk + "_postlayout",
                block = block,
                schematic = schematic,
                pdk = pdk,
                shard_count = shard_count,
                layout = drawn,
                extracted = name + "_" + pdk + "_extracted.spice",
                lvs = name + "_" + pdk + "_lvs_report.binpb",
                process_libraries = process_libraries,
            ))
            signoff_reports[pdk + "|postlayout"] = reports[-1]

            # Its results after layout beside those before it, as a page: the
            # spec view that a block with a layout is read by.
            _spec_view(
                name = name + "_" + pdk + "_spec_view",
                postlayout_report = ":%s_%s_postlayout_report" % (name, pdk),
                postlayout_simulations = ":%s_%s_postlayout_simulations" % (name, pdk),
                schematic_report = ":%s_%s_report" % (name, pdk),
                schematic_simulations = ":%s_%s_simulations" % (name, pdk),
                suffix = "_spec_view",
                layout_view = ":%s_%s_gds_view" % (name, pdk),
                **_view_attributes(name, block, pdk, "spec_view")
            )
            programs.append(":%s_%s_postlayout_block_under_test" % (name, pdk))
            planners.append(":%s_%s_postlayout_block_under_test" % (name, pdk))

    # Each once: a Rust program is every process's (`binary`).
    programs = list({program: None for program in programs})
    checking = list({program: None for program in checking})

    # That none of them carries signoff.proto's generated code, so that a
    # new hazard or an edit of a sign-off answer's message reruns none of
    # them (decisions/pdks_and_tools.md, "A sign-off answer is in a file
    # that only its readers load, ...").
    if programs:
        ledare_repo = Label("//ledare:internal").repo_name
        signoff_pb2 = ("../%s/" % ledare_repo if ledare_repo else "") + "ledare/pdk/signoff_pb2.py"
        no_dependency_test(
            name = name + "_signoff_imports_test",
            size = "small",
            tags = ["ledare_check_signoff_imports"],
            programs = programs,
            forbidden = [signoff_pb2],
            why = "The programs of its checks that don't load a sign-off file may not depend on //ledare/pdk:signoff_py_pb2, so that a new hazard reruns none of them (decisions/pdks_and_tools.md, \"A sign-off answer is in a file that only its readers load, ...\")",
        )

    # That the programs of its checks, which draw nothing, carry no file of
    # any PDK nor Ledare's copies of their models, which they don't read
    # (decisions/pdks_and_tools.md, "DRC, LVS and extraction depend on the
    # PDK's files that their tools read, ..."), nor the block's layout's
    # file, nor the routing, the lowering's program
    # or HiGHS, which only drawing uses (decisions/blocks.md, "A block's
    # layout code is apart from its other code, ..."); and that its spec
    # checks' programs that build the block under test carry no scipy, as
    # the runner plans and reports, and the expectation core holds the
    # quantiles that bound a statistic (ledare/spec/quantiles.rs), so that a
    # dependency that brought it back fails here, at analysis.
    pdk_files = [Label("@%s//:%s" % (REPOSITORIES[pdk], pdk)) for pdk in PDKS] + [
        Label("//ledare/pdk:%s_%s" % (pdk, copy))
        for pdk in PDKS
        for copy in ("models", "mismatch_models")
    ]
    drawing = [
        Label("//ledare/layout/routing/lowering"),
        Label("//ledare/layout/routing/lowering/program:lower"),
        # Nor what draws a stick diagram or a procedural layout, the
        # framework's actions' own.
        Label("//ledare/layout/stick:diagram"),
        Label("//ledare/layout/procedural:script"),
    ] if layout_files else []

    # A block without a layout has no layout check's programs (`checking`),
    # but its spec checks' (`planners`) still build its code: the test holds
    # those alone.
    if checking or planners:
        no_dependency_test(
            name = name + "_check_imports_test",
            size = "small",
            tags = ["ledare_check_check_imports"],
            programs = checking + planners,
            forbidden = layout_files,
            forbidden_targets = pdk_files + drawing,
            why = "The programs of its checks, which read what its layout's action drew and draw nothing, depend on its code without its layout's (name_schematic) and on its PDK's descriptor, no PDK file nor copy of the models (decisions/blocks.md, \"A block's layout code is apart from its other code, ...\"; decisions/pdks_and_tools.md, \"DRC, LVS and extraction depend on the PDK's files that their tools read, ...\")",
        )

    if planners:
        no_dependency_test(
            name = name + "_planner_imports_test",
            size = "small",
            tags = ["ledare_check_check_imports"],
            programs = planners,
            forbidden_targets = [Label("@pypi//scipy")],
            why = "A spec check's program that builds the block under test carries no scipy, as the runner plans and reports, and the expectation core holds the quantiles that bound a Monte Carlo statistic, scipy's, compiled in (ledare/spec/quantiles.rs; decisions/netlists_and_simulation.md, \"A spec check's simulations and reports are rules ...\")",
        )

    # That no program of its actions, its layout's, its checks' reports',
    # their planning's and simulations', those of its circuits and
    # parameters in binary, its layout's render and GDS view, and its bench's
    # scenes and render, contains a library
    # tagged `judges`, a test's judging code, nor names a judging library's
    # source, so that an edit of how a test judges reruns its tests alone
    # (decisions/signoff.md, "No action's program contains a test's
    # judging code"). The targets' every attribute is followed, so a check's
    # new tool is held with no edit here. Not its schematic's render and
    # view, which fail analysis for a variant of a block without a schematic
    # file, and the view for a script's: their programs are their rules' own,
    # the same for every block, and
    # //ledare/tests/schi_block_test:schematic_render_judging_imports_test
    # holds them.
    no_judging_test(
        name = name + "_judging_imports_test",
        size = "small",
        tags = ["ledare_check_check_imports"],
        actions = sorted(signoff_reports.values()) + [
            ":%s_%s_%s" % (name, pdk, target)
            for pdk in processes
            for target in ["schematic_circuit", "parameters_binary", "parameters_view"] + (["render", "gds_view", "view"] if layout else []) + (["requirements_binary", "bench_render"] if spec else [])
        ],
    )

    # Golden hashes of what the layout draws from the parameters on every
    # PDK, which the layout actions drew, when the target opts in via
    # `layout_golden`; see "Changing what layout code draws" in
    # docs/layout.md.
    if layout and golden:
        _block_golden_test(
            name = name + "_layout_golden",
            block = block,
            prefix = name,
            processes = processes,
            golden = golden,
            golden_spdx = golden_spdx,
            size = size,
        )

    # The datasheet of its spec's reports, for every block and variant with
    # a spec.
    if spec:
        _qualification_table(name, reports, processes, unsimulated, declined_estimates, estimate_overrides)

    # What a foundry's sign-off asks of the block, check by check, on each
    # process, for every block and variant.
    _signoff_table(name, block, processes, signoff_reports)

    # The sign-off view's data and view per PDK (`name_<pdk>_signoff_data`,
    # `name_<pdk>_signoff_view`, manual).
    _signoff_data_targets(name, block, processes, signoff_reports, layout = bool(layout))

    # The combined tabbed info view per PDK (`name_<pdk>_info_view`, manual),
    # composing the block's or variant's available views in order: Schematic
    # (first and default when drawn), Parameters & Requirements, Layout, Spec,
    # and Signoff.
    _info_view_targets(
        name = name,
        block = block,
        processes = processes,
        drawn_schematic = drawn_schematic,
        layout = bool(layout),
        spec = bool(spec),
    )

    # Checks variants of the parameters against the spec, which a block
    # may lack; see docs/sweeps.md. It
    # depends on the library, also if the block is unfinished: a sweep is
    # how to explore fixes.
    if not spec:
        return
    _sweep_arguments(
        name = name + "_sweep_arguments",
        block = block,
        tags = ["manual"],
        visibility = ["//visibility:private"],
        **(_SWEEP_TOOLS if layout else {})
    )
    py_binary(
        python_version = PYTHON_VERSION,
        name = name + "_sweep",
        main_module = "ledare.sweep.main",
        args = ["@$(rlocationpath :" + name + "_sweep_arguments)"],
        data = [":" + name + "_sweep_arguments"],
        deps = [
            block,
            measurement_types,
            Label("//ledare/sweep:main"),
        ] + spec_libraries + [Label("//ledare/pdk:" + pdk) for pdk in processes] + [
            # Ledare's estimates of a mismatch that a PDK's models don't
            # draw, which its variants' samples deal, and of a finger's
            # stress that they leave out, which its variants' extracted
            # fingers take, as the block's checks' do.
            Label("//ledare/pdk:%s_%s" % (pdk, estimate))
            for pdk in processes
            for estimate in estimates_of(pdk, "mismatch") + estimates_of(pdk, "stress")
        ] + [
            # And of a check's figures that a PDK leaves out, which its
            # variants' checks hold, as the block's checks do.
            Label("//ledare/pdk:%s_%s" % (pdk, estimate))
            for pdk in processes
            for estimate in estimates_of(pdk, "signoff")
        ] + (list({
            # The programs of the checks that read the pool beside the
            # electromigration check (`_SWEPT_POOL_CHECKS`).
            traits.program: None
            for traits in _SWEPT_POOL_CHECKS.values()
        }) if layout else []),
    )

def _qualification_table(name, reports, processes, unsimulated = {}, declined_estimates = {}, estimate_overrides = {}):
    """The binary that renders a block's qualification table, and its launcher.

    The binary, `name_qualification_table`, prints the datasheet of the
    block's reports, or writes it where its `--output` says; the launcher,
    `name_qualification_table_launcher`, writes it as
    `name_qualification.md` at the package in the directory that
    `//ledare/tables:render` gives it (ledare/tables/tables.bzl). Both
    run ledare/spec/qualification.py on `reports`, the labels of the
    block's spec checks' reports, so that `bazel run` of the binary builds
    them first, and neither reads a report that an earlier build left in
    `bazel-testlogs` or `bazel-bin` (decisions/specs.md, "A block's
    qualification table is rendered from its reports, ...").

    Args:
      name: The block's name.
      reports: The labels of the block's checks' reports.
      processes: The block's processes.
      unsimulated: What the block's spec checks leave out, and why
        (`ledare_block`'s `unsimulated`), which the table says, as the
        reports don't: their actions get the kinds alone.
      declined_estimates: Ledare's estimates that the block declines, and
        why (`ledare_block`'s `declined_estimates`), as `unsimulated`: the
        actions get the names alone.
      estimate_overrides: The block's own figures in place of Ledare's
        estimates, by process, and why (`estimate_overrides`): the actions
        get the values alone.
    """
    package = native.package_name()
    binary = name + "_qualification_table"
    reasons = unsimulated_arguments(unsimulated) + estimate_reason_arguments(declined_estimates, estimate_overrides, processes, reads = ["mismatch", "stress"])
    target = "--target=//%s:%s" % (package, binary)
    py_binary(
        python_version = PYTHON_VERSION,
        name = binary,
        testonly = True,
        main_module = "ledare.spec.qualification",
        args = [target] + [_quoted(line) for line in reasons] + ["$(rlocationpaths %s)" % report for report in reports],
        data = reports,
        deps = [Label("//ledare/spec:qualification")],
    )
    ledare_table(
        name = binary + "_launcher",
        testonly = True,
        writer = ":" + binary,
        path = name + "_qualification.md",
        writer_args = [target] + reasons + ["$(rlocationpaths %s)" % report for report in reports],
        data = reports,
        visibility = ["//visibility:private"],
    )

# The checks of a layout whose reports the sign-off table reads, each
# `<block>_<pdk>_<check>_report` (`_layout_targets`, `_layout_checks`): with
# the spec's before and after layout, every check of the block.
_TABLE_CHECKS = [
    "drc",
    "lvs",
    "signoff",
    "matching",
    "symmetry",
    "electromigration",
    "voltages",
    "resistor_currents",
    "preferred_resistor_currents",
    "high_voltage_wells",
    "poly_currents",
    "narrow_poly",
    "hot_carriers",
    "diode_bias",
]

# All generated check families. Aggregate suites use the same names as the
# tests' tags; the report-backed layout checks come from the table's catalogue.
BLOCK_TEST_CHECKS = _TABLE_CHECKS + [
    "spec",
    "postlayout",
    "children",
    "circuit_parity",
    "generated_module",
    "layout_golden",
    "purity",
    "signoff_imports",
    "check_imports",
]

def _check_test(check, **kwargs):
    if check not in BLOCK_TEST_CHECKS:
        fail("no aggregate suite for Ledare check %s" % check)
    kwargs["tags"] = kwargs.get("tags", []) + ["ledare_check_" + check]
    kwargs["env"] = SINGLE_CPU_ENV | (kwargs.get("env") or {})
    py_test(python_version = PYTHON_VERSION, **kwargs)

# The checks of a layout whose tests the tests' Rust programs judge, every
# one's (//ledare/signoff/reading_tests, and //ledare/signoff/answers_tests
# of `drc` and `signoff`; proposals/done/layout_in_rust.md, steps 16i-11 and
# 16i-12), so that none ran ledare/signoff/reading.py, which 16i-15h
# deleted.
_READING_PROGRAM_CHECKS = [
    "drc",
    "signoff",
    "lvs",
    "symmetry",
    "matching",
    "electromigration",
    "voltages",
    "resistor_currents",
    "preferred_resistor_currents",
    "high_voltage_wells",
    "poly_currents",
    "narrow_poly",
    "hot_carriers",
    "diode_bias",
]

def _reading_test_impl(ctx):
    program = ctx.executable.program
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)
    runfiles = ctx.runfiles(files = ctx.files.data).merge_all(
        [target[DefaultInfo].default_runfiles for target in ctx.attr.data] +
        [ctx.attr.program[DefaultInfo].default_runfiles],
    )
    return [DefaultInfo(executable = executable, runfiles = runfiles)]

# A test of a layout's check that the tests' Rust program judges, or a
# block's own golden test (`_block_golden_test`): the program, run on the
# test's `args` and `data`, the file of its arguments.
_reading_test = rule(
    implementation = _reading_test_impl,
    test = True,
    attrs = {
        "data": attr.label_list(allow_files = True),
        # The program: the tests' of a layout's checks, the answers'
        # program of DRC's, or the block golden test's.
        "program": attr.label(
            default = "//ledare/signoff/reading_tests:reading",
            executable = True,
            cfg = "target",
        ),
    },
)

def _layout_check_test(check, **kwargs):
    """The test of a layout's check, of the tests' Rust program that judges it.

    Args:
      check: The check's key, its test's tag's.
      **kwargs: The test's attributes: its name, size, `args` and `data`.
    """
    if check not in _READING_PROGRAM_CHECKS:
        fail("no tests' program judges Ledare check %s" % check)
    if check not in BLOCK_TEST_CHECKS:
        fail("no aggregate suite for Ledare check %s" % check)
    kwargs["tags"] = kwargs.get("tags", []) + ["ledare_check_" + check]
    if check in ("drc", "signoff"):
        kwargs["program"] = Label("//ledare/signoff/answers_tests:answers_reading")
    _reading_test(**kwargs)

def _package_check_suites():
    # With tests omitted, Bazel collects all matching tests in this package
    # after loading it, including later block and variant declarations.
    # One suite per package suffices however many blocks it declares.
    for check in BLOCK_TEST_CHECKS:
        name = "ledare_" + check + "_tests"
        if not native.existing_rule(name):
            native.test_suite(
                name = name,
                tags = ["ledare_check_" + check],
            )

def _draws_diagram(info):
    """Whether a block, or one that it places at any depth, has a diagram.

    A diagram's cells state single cuts without a reason, as the exceptions
    file gives it: the sign-off table then gives the exceptions file's
    reason.

    Args:
      info: The block's LedareBlockInfo.

    Returns:
      Whether it or a child at any depth draws from its stick diagram.
    """
    level = [info]
    for _ in range(100):
        if not level:
            return False
        if [found for found in level if found.diagram]:
            return True
        level = [child.info for found in level for child in found.children.values()]
    fail("a block's children are nested more than 100 deep")

def _compiled_reports(ctx, check, reports):
    """A spec check's reports, compiled to binary for a program that reads them.

    Each shard's textproto of `ledare.SpecReport`, compiled as `binary_proto`
    compiles a textproto, by the descriptors of `_spec_report_proto`,
    `<label>_<check>_report_<shard>.binpb`: what the sign-off table's Rust
    reads (proposals/done/signoff_table_in_rust.md, "The spec's reports"), and
    the spec views'.

    Args:
      ctx: The rule's context, with `_spec_report_proto` and
        `_binary_proto_compiler`.
      check: The check, as the files' names say it.
      reports: The check's shards' textprotos, in their order.

    Returns:
      The binaries, in the shards' order.
    """
    binaries = []
    for index, text in enumerate(reports):
        binary = ctx.actions.declare_file("%s_%s_report_%d.binpb" % (ctx.label.name, check, index))
        binary_proto_action(
            ctx,
            src = text,
            out = binary,
            message = "ledare.SpecReport",
            descriptor_sets = ctx.attr._spec_report_proto[ProtoInfo].transitive_descriptor_sets,
        )
        binaries.append(binary)
    return binaries

def _one_file(ctx, attribute, pdk):
    """The one file of `attribute`'s label for `pdk`, of a string-keyed label dict."""
    found = getattr(ctx.attr, attribute).get(pdk)
    if not found:
        fail("%s: %s names no file for %s" % (ctx.label, attribute, pdk))
    files = found[DefaultInfo].files.to_list()
    if len(files) != 1:
        fail("%s: %s's %s is %d files, not one" % (ctx.label, attribute, pdk, len(files)))
    return files[0]

_SignoffArgumentsInfo = provider(
    doc = "A sign-off table or data arguments file and the files that its paths name.",
    fields = {
        "file": "The `.args` File.",
        "inputs": "A depset of the `.args` File and every File that its arguments name.",
    },
)

def _execpath(_ctx, file):
    return file.path

def _signoff_table_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    path_of = _execpath if ctx.attr.exec_paths else _rlocationpath
    for pdk in ctx.attr.processes:
        check_process(info, pdk)
    processes = ctx.attr.processes or info.processes
    args = ["--block=" + info.block]
    if info.layout:
        args.append("--layout")
    if _draws_diagram(info):
        args.append("--diagram")
    if info.spec:
        args.append("--spec")
    args += ["--check=" + check for check in sorted(CHECKS)]
    args += ["--unfinishing=" + check for check, rules in sorted(CHECKS.items()) if rules.unfinished]
    args += unsimulated_arguments(info.unsimulated)
    args += estimate_reason_arguments(info.declined_estimates, info.estimate_overrides, processes)
    args += estimate_figure_arguments(info.estimate_overrides, processes)

    # Each estimate of a check's figures and each of its readers.
    args += [
        "--estimate=%s|%s|%s|%s" % (name, ",".join(estimate.pdks), estimate.answers, estimate.unit)
        for name, estimate in sorted(ESTIMATES.items())
        if estimate.fills == "signoff"
    ]
    args += [
        "--estimate-reader=%s|%s" % (reader, ",".join(answers))
        for reader, answers in sorted(ESTIMATE_READERS.items())
    ]
    files = []
    for pdk in processes:
        args.append("--process=" + pdk)

        # The PDK's answers as the table's set fills them, and its
        # descriptor.
        for flag, attribute in (("--answers", "answers"), ("--descriptor", "descriptors")):
            file = _one_file(ctx, attribute, pdk)
            args.append("%s=%s" % (flag, path_of(ctx, file)))
            files.append(file)
        for key, target in ctx.attr.reports.items():
            process, _, check = key.partition("|")
            if process != pdk:
                continue
            if check in ("spec", "postlayout"):
                found = _compiled_reports(ctx, pdk + "_" + check, target[DefaultInfo].files.to_list())
                args += ["--report=%s|%s" % (check, path_of(ctx, file)) for file in found]
                files += found
                continue
            if LedareDrcInfo in target:
                # With the directory of KLayout's report, whose rules that a
                # deck checked the DRC test's verdict reads, as the table's.
                drc = target[LedareDrcInfo]
                args += [
                    "--report=%s|%s" % (check, path_of(ctx, drc.report)),
                    "--report=drc_files|" + path_of(ctx, drc.files),
                ]
                files += [drc.report, drc.files]
                continue
            if LedareLvsInfo in target:
                found = [target[LedareLvsInfo].report]
            elif LedareLayoutInfo in target:
                found = [target[LedareLayoutInfo].circuit]
            else:
                found = target[DefaultInfo].files.to_list()
            args += ["--report=%s|%s" % (check, path_of(ctx, file)) for file in found]
            files += found
        listed = _listed_arguments(ctx, info, pdk, sorted(CHECKS), path_of = path_of)
        args += listed.args
        files += listed.files
        guideline_file = info.guideline_files.get(pdk)
        if guideline_file:
            args.append("--listed-guidelines=" + path_of(ctx, guideline_file))
            files.append(guideline_file)
        transient_file = info.transient_figures_files.get(pdk)
        if transient_file:
            args.append("--transient-figures=" + path_of(ctx, transient_file))
            files.append(transient_file)
    out = _arguments_file(ctx, args)
    return [
        DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = [out] + files),
        ),
        _SignoffArgumentsInfo(
            file = out,
            inputs = depset([out] + files),
        ),
    ]

# The sign-off table's arguments, a file of them, one a line, which its
# binary reads (`@` and its path in the runfiles; see
# ledare/signoff/table/arguments.rs): what the block is (its label, whether
# it has a layout and a spec), the checks whose listed shortfall marks a
# block unfinished, from `CHECKS`, what it takes of Ledare's estimates,
# with why, and each estimate of a check's figures and each of their
# readers (`--estimate`, `--estimate-reader`); then, on each of its
# processes, the PDK's answers of the table's set and its descriptor
# (`--answers`, `--descriptor`), every check's report there, the spec's
# shards compiled to binary (`_compiled_reports`), the circuit that its
# layout drew and its extracted exceptions, guideline declines and transient
# figures, from its LedareBlockInfo. With the reports and extracted exceptions
# in its runfiles. With `exec_paths`, paths are written relative to the execution
# root (`file.path`) for build actions (`_signoff_data`); with `processes`,
# only the named PDKs are emitted.
_signoff_table_arguments = rule(
    implementation = _signoff_table_arguments_impl,
    attrs = {
        # Each process's answers file of the table's set (`table` of
        # ANSWERS in ledare/pdk/answers.bzl) and its compiled descriptor,
        # by the PDK's name.
        "answers": attr.string_keyed_label_dict(allow_files = [".binpb"]),
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "descriptors": attr.string_keyed_label_dict(allow_files = [".binpb"]),
        # Write execroot paths (`file.path`) instead of runfiles rlocations,
        # for build actions such as `_signoff_data`.
        "exec_paths": attr.bool(default = False),
        # Subset of the block's processes to emit; empty emits all.
        "processes": attr.string_list(),
        # Every check's report, by "<pdk>|<check>": the checks of
        # `_TABLE_CHECKS`, `spec` (its shards) and `postlayout`; DRC's
        # with the directory of its files, as `drc_files`; and the
        # layout's circuit, as `circuit`.
        "reports": attr.string_keyed_label_dict(mandatory = True),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        # The proto of a spec check's report, whose descriptors its
        # reports compile by.
        "_spec_report_proto": attr.label(
            default = "//ledare/spec:spec_report_proto",
            providers = [ProtoInfo],
        ),
    },
)

def _signoff_table(name, block, processes, reports):
    """The binary that renders a block's sign-off table, its launcher and its test.

    The binary, `name_signoff_table`, prints the sign-off table of the
    block's checks' reports on every process, by what the block lists, or
    writes it where its `--output` says, and its data, a `SignoffTable`
    (ledare/signoff/table/signoff_table.proto), where its `--data` says; the
    launcher, `name_signoff_table_launcher`, writes it as `name_signoff.md`
    at the package in the directory that `//ledare/tables:render` gives it
    (ledare/tables/tables.bzl). Both run the crate signoff_table's binary,
    //ledare/signoff/table:signoff_table (`signoff_table_binary`,
    ledare/signoff/table/table.bzl), on a file of arguments that a rule
    writes from the block's LedareBlockInfo and the reports, so that `bazel
    run` of the binary builds the reports first, and neither reads a report
    that an earlier build left in `bazel-testlogs` or `bazel-bin`, as the
    qualification table's (`_qualification_table`). Neither is an action:
    what the block lists reaches tests and binaries alone
    (decisions/signoff.md, "A check's action measures, and its test
    judges by what the block lists"). The test,
    `name_signoff_table_consistency_test`, runs the binary and holds its
    markdown and its data to the table that the crate composes, and the
    data's words to its structure (decisions/signoff.md, "The sign-off
    table is data: ...").

    Args:
      name: The block's name.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      processes: The block's processes, whose PDKs' answers the table reads.
      reports: Every check's report, by "<pdk>|<check>".
    """
    package = native.package_name()
    binary = name + "_signoff_table"
    target = "//%s:%s" % (package, binary)
    _signoff_table_arguments(
        name = binary + "_arguments",
        testonly = True,
        block = block,
        reports = reports,
        answers = {pdk: Label("//ledare/pdk:%s_table_answers" % pdk) for pdk in processes},
        descriptors = {pdk: Label("//ledare/pdk:%s_descriptor_binpb" % pdk) for pdk in processes},
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    signoff_table_binary(
        name = binary,
        testonly = True,
        arguments = ":" + binary + "_arguments",
        target = target,
    )
    ledare_table(
        name = binary + "_launcher",
        testonly = True,
        writer = ":" + binary,
        path = name + "_signoff.md",
        visibility = ["//visibility:private"],
    )
    signoff_table_consistency_test(
        name = binary + "_consistency_test",
        size = "small",
        arguments = ":" + binary + "_arguments",
        table = ":" + binary,
        target = target,
    )

def _signoff_data_impl(ctx):
    args_info = ctx.attr.arguments[_SignoffArgumentsInfo]
    out = ctx.outputs.data
    single_cpu_action(
        ctx,
        runner = ctx.attr._signoff_data[DefaultInfo].files_to_run,
        args = [
            "--target=" + ctx.attr.target,
            "--data=" + out.path,
            "--only-process=" + ctx.attr.pdk,
            "@" + args_info.file.path,
        ],
        inputs = args_info.inputs,
        outputs = [out],
        mnemonic = "LedareSignoffData",
        progress_message = "Composing sign-off data of %{label}",
    )
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out]),
    )]

# Manual action (`name_<pdk>_signoff_data`) writing `name_<pdk>_signoff_data.binpb`,
# the binary `SignoffTable` protobuf for one block (or variant) and one PDK,
# as the sign-off view's data. Exempted from the no-judging rule as a manual
# view data action (decisions/signoff.md, "No action's program contains
# a test's judging code"); `testonly` as the checks' reports are.
_signoff_data = rule(
    implementation = _signoff_data_impl,
    attrs = {
        "arguments": attr.label(mandatory = True, providers = [_SignoffArgumentsInfo]),
        "data": attr.output(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "target": attr.string(mandatory = True),
        "_signoff_data": attr.label(
            default = "//ledare/signoff/table:signoff_data",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _signoff_view_impl(ctx):
    out = ctx.outputs.html
    base_args = [
        "--table=" + ctx.file.data.path,
        "--pdk=" + ctx.attr.pdk,
    ]
    if ctx.attr.probe_group:
        base_args.append("--probe-group=" + ctx.attr.probe_group)
    layout = []
    if getattr(ctx.attr, "layout_view", None):
        layout = ctx.attr.layout_view[OutputGroupInfo].fragment.to_list()
        base_args += ["--layout=" + found.path for found in layout]
    inputs = [ctx.file.data] + layout
    single_cpu_action(
        ctx,
        runner = ctx.attr._signoff_view[DefaultInfo].files_to_run,
        args = base_args + ["--output=" + out.path],
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareSignoffView",
        progress_message = "Rendering sign-off view of %{label}",
    )

    # The view alone, for a page that holds several (e.g. ledare/view/tabs),
    # in the `fragment` output group: a separate lazy action that runs only
    # when requested.
    fragment = ctx.actions.declare_file(ctx.label.name + "_fragment.html")
    single_cpu_action(
        ctx,
        runner = ctx.attr._signoff_view[DefaultInfo].files_to_run,
        args = base_args + [
            "--fragment",
            "--output=" + fragment.path,
        ],
        inputs = inputs,
        outputs = [fragment],
        mnemonic = "LedareSignoffViewFragment",
        progress_message = "Rendering sign-off view of %{label} as a fragment",
    )
    return [
        DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = [out]),
        ),
        OutputGroupInfo(fragment = depset([fragment])),
    ]

# Manual action (`name_<pdk>_signoff_view`) writing `name_<pdk>_signoff_view.html`,
# the interactive sign-off view for one block (or variant) and one PDK, plus its
# composable fragment (`name_<pdk>_signoff_view_fragment.html`) in the `fragment`
# output group, from `name_<pdk>_signoff_data` and, where the block has a layout,
# the `fragment` output group of `name_<pdk>_gds_view`. Its renderer links no
# judging crate; `testonly` as the checks' reports and sign-off data it reads are.
_signoff_view = rule(
    implementation = _signoff_view_impl,
    attrs = {
        "data": attr.label(mandatory = True, allow_single_file = True),
        "html": attr.output(mandatory = True),
        # The layout's view of a block with a layout, its `name_<pdk>_gds_view`,
        # whose `fragment` output group the page embeds for its "On the layout"
        # tab.
        "layout_view": attr.label(),
        "pdk": attr.string(mandatory = True),
        "probe_group": attr.string(),
        "_signoff_view": attr.label(
            default = "//ledare/view/signoff:signoff_view",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _signoff_data_targets(name, block, processes, reports, layout = False):
    """Per-PDK manual sign-off data (`name_<pdk>_signoff_data`) and view (`name_<pdk>_signoff_view`) targets."""
    package = native.package_name()
    target = "//%s:%s_signoff_table" % (package, name)
    for pdk in processes:
        stem = "%s_%s_signoff_data" % (name, pdk)
        pdk_reports = {
            key: report
            for key, report in reports.items()
            if key.partition("|")[0] == pdk
        }
        _signoff_table_arguments(
            name = stem + "_arguments",
            testonly = True,
            answers = {pdk: Label("//ledare/pdk:%s_table_answers" % pdk)},
            block = block,
            descriptors = {pdk: Label("//ledare/pdk:%s_descriptor_binpb" % pdk)},
            exec_paths = True,
            processes = [pdk],
            reports = pdk_reports,
            tags = ["manual"],
            visibility = ["//visibility:private"],
        )
        _signoff_data(
            name = stem,
            testonly = True,
            arguments = ":" + stem + "_arguments",
            data = stem + ".binpb",
            pdk = pdk,
            tags = ["manual"],
            target = target,
            visibility = ["//visibility:private"],
        )
        view_stem = "%s_%s_signoff_view" % (name, pdk)
        _signoff_view(
            name = view_stem,
            testonly = True,
            data = ":" + stem,
            html = view_stem + ".html",
            layout_view = ":%s_%s_gds_view" % (name, pdk) if layout else None,
            pdk = pdk,
            probe_group = "//%s:%s@%s" % (package, name, pdk),
            tags = ["manual"],
        )

def _info_view_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    circ = ctx.attr.circuit[_SchematicCircuitInfo]

    tabs = []
    if ctx.attr.schematic_view != None:
        tabs.append(("Schematic", ctx.attr.schematic_view[OutputGroupInfo].fragment.to_list()[0]))
    elif circ.scene:
        # Variant of a drawn `.schi` block: its macro cannot read the block's
        # schematic extension at load time, so it leaves `schematic_view`
        # unset to avoid failing analysis on `.schi.star` variants, and
        # generates the schematic fragment here when `circ.scene` is present.
        schem_frag = ctx.actions.declare_file(ctx.label.name + "_schematic_fragment.html")
        view_children = ctx.attr.block[_BlockViewChildrenInfo].children if _BlockViewChildrenInfo in ctx.attr.block else {}
        spec = _schematic_view_action_spec(info, circ, view_children)
        single_cpu_action(
            ctx,
            runner = ctx.attr._schematic_view[DefaultInfo].files_to_run,
            args = spec.args + ["--fragment", "--output=" + schem_frag.path],
            inputs = spec.inputs.to_list(),
            outputs = [schem_frag],
            mnemonic = "LedareSchematicView",
            progress_message = "Writing the schematic view of %{label} as a fragment",
        )
        tabs.append(("Schematic", schem_frag))

    if ctx.attr.parameters_view != None:
        tabs.append(("Parameters & Requirements", ctx.attr.parameters_view[OutputGroupInfo].fragment.to_list()[0]))

    if ctx.attr.layout_view != None:
        tabs.append(("Layout", ctx.attr.layout_view[OutputGroupInfo].fragment.to_list()[0]))

    if ctx.attr.spec_view != None:
        tabs.append(("Spec", ctx.attr.spec_view[OutputGroupInfo].fragment.to_list()[0]))

    tabs.append(("Signoff", ctx.attr.signoff_view[OutputGroupInfo].fragment.to_list()[0]))

    block_name = info.block.rpartition(":")[2] or info.block
    title = "%s (%s)" % (block_name, pdk) if pdk else block_name
    base_args = [
        "--tab=%s=%s" % (tab_title, frag.path)
        for tab_title, frag in tabs
    ] + ["--title=" + title]
    inputs = [frag for _, frag in tabs]

    out = ctx.outputs.html
    fragment = ctx.actions.declare_file(ctx.label.name + "_fragment.html")
    for output, extra, mnemonic in [
        (out, [], "LedareInfoView"),
        (fragment, ["--fragment"], "LedareInfoViewFragment"),
    ]:
        single_cpu_action(
            ctx,
            runner = ctx.attr._tab_view[DefaultInfo].files_to_run,
            args = base_args + extra + ["--output=" + output.path],
            inputs = inputs,
            outputs = [output],
            mnemonic = mnemonic,
            progress_message = "Composing info view of %{label}" + (" as a fragment" if extra else ""),
        )
    return [
        DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = [out]),
        ),
        OutputGroupInfo(fragment = depset([fragment])),
    ]

# Manual action (`name_<pdk>_info_view`) writing `name_<pdk>_info_view.html`
# (and `name_<pdk>_info_view_fragment.html` in its `fragment` output group),
# composing all available views for one block or variant on one PDK under a
# top-level tab bar (`//ledare/view/tabs:tab_view`): Schematic (first and
# active by default for drawn `.schi` blocks and their variants), Parameters &
# Requirements, Layout, Spec, and Signoff. Adds no dependencies to `_block`;
# `testonly` as its upstream spec and sign-off views are.
_info_view = rule(
    implementation = _info_view_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "circuit": attr.label(mandatory = True, providers = [_SchematicCircuitInfo]),
        "html": attr.output(mandatory = True),
        "layout_view": attr.label(),
        "parameters_view": attr.label(),
        "pdk": attr.string(mandatory = True),
        "schematic_view": attr.label(),
        "signoff_view": attr.label(mandatory = True),
        "spec_view": attr.label(),
        "_schematic_view": attr.label(
            default = "//ledare/view/schematic:schematic_view",
            executable = True,
            cfg = "exec",
        ),
        "_tab_view": attr.label(
            default = "//ledare/view/tabs:tab_view",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _info_view_targets(name, block, processes, drawn_schematic, layout, spec):
    """Per-PDK manual combined tabbed info view (`name_<pdk>_info_view`) targets."""
    for pdk in processes:
        stem = "%s_%s_info_view" % (name, pdk)
        _info_view(
            name = stem,
            testonly = True,
            block = block,
            circuit = ":%s_%s_schematic_circuit" % (name, pdk),
            html = stem + ".html",
            layout_view = ":%s_%s_view" % (name, pdk) if layout else None,
            parameters_view = ":%s_%s_parameters_view" % (name, pdk),
            pdk = pdk,
            schematic_view = ":%s_%s_schematic_view" % (name, pdk) if drawn_schematic else None,
            signoff_view = ":%s_%s_signoff_view" % (name, pdk),
            spec_view = ":%s_%s_spec_view" % (name, pdk) if spec else None,
            tags = ["manual"],
        )

# The rules that write the arguments of a golden test, a sweep, the
# symmetry, matching and children tests and the tests of the checks that
# read the electromigration check's pool, that check's own among them, and
# their reports, the symmetry check's readings and the PDK's estimates of a
# mismatch that its pool and readings take, and that build a parent's or a variant's
# parameters and a variant's requirements, for Ledare's own analysis tests
# (ledare/tests/known_failure_test, ledare/tests/scheduling_test,
# ledare/tests/variant_test, framework_tests), which make them on their
# own to test how they fail, a variant's parameters from its block's
# target alone, the pool's checks', symmetry and matching tests' arguments
# and the pool's checks' reports from a block's provider with shortfalls
# that no fixture has, the symmetry check's pool and readings of a block
# that takes Ledare's estimates of a mismatch as no fixture's layout does,
# or the children test's of a real parent whose
# children state lifetimes, which no fixture's do: made by the macros, a
# failing one would break every test that reads it, and a block's are
# private to its package. Blocks use the macros.
rules_for_tests = struct(
    block = _block,
    layout_edit = _layout_edit,
    exceptions_extract = _exceptions_extract,
    facts = _facts,
    parameters_descriptors = _parameters_descriptors,
    spec_check_report = _spec_check_report,
    block_parameters = _block_parameters,
    variant_requirements = _block_requirements,
    golden_arguments = _golden_arguments,
    sweep_arguments = _sweep_arguments,
    symmetry_arguments = _symmetry_arguments,
    symmetry_readings = _symmetry_readings,
    mismatch_estimate_files = _mismatch_estimate_files,
    pool_arguments = _pool_arguments,
    pool_report = _pool_report,
    pool_readings = _pool_readings,
    block_answers = _block_answers,
    pool_check_answers = _pool_check_answers,
    stress_coefficient_files = _stress_coefficient_files,
    matching_arguments = _matching_arguments,
    children_arguments = _children_arguments,
)
