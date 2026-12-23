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
load("//ledare/layout:layout.bzl", "LedareCellsInfo", "LedareCircuitInfo", "LedareExtractionInfo", "LedareLayoutInfo", "LedareLvsInfo", "block_layout", "extraction_result", "layout_extraction", "layout_gds", "layout_lvs", "layout_output_files", "layout_process", "layout_view")
load("//ledare/lint:pdk_names.bzl", "BLOCK_CODE")
load("//ledare/schematic/procedural:script.bzl", "FINISH", "GENERATOR_FILE_ATTRS", "SCHEMATIC_KINDS", "generator_file_action", "generator_identity_action", "schematic_kind", "schematic_problems", "schematic_stem", "script_circuit_actions")
load("//ledare/signoff/table:table.bzl", "signoff_table_binary", "signoff_table_consistency_test")
load("//ledare/spec:report.bzl", "spec_report")
load("//ledare/spec:simulation.bzl", "DEFAULT_STAGES", "RunnerPoolInfo", "SYMMETRY_ATTRS", "SYMMETRY_STAGES", "SimulationsInfo", "answered_calls", "drawn_or_circuit", "electromigration_pool", "file_arguments", "first_round_name", "listed_pool", "pool_files", "pool_reading_files", "pool_readings_arguments", "resolved_readings_action", "result_directories", "signoff_block_files", "signoff_pdk_files", "simulation_schedule", "spec_pool", "symmetry_inputs", "symmetry_pool")
load("//ledare/sweep:sweep_parts.bzl", _sweep_child = "sweep_child", _sweep_entry_name = "sweep_entry_name", _sweep_parts = "sweep_parts", _sweep_targets = "sweep_targets")
load("//ledare/tables:tables.bzl", "ledare_table")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")
load(":block_attributes.bzl", "CHILD_FORMS", "child_forms_problem", "in_package", "layout_golden_problem", "library_name_problem", "pex_of", "pex_problem", "processes_of", "written")
load(":block_info.bzl", "LedareBlockInfo", "LedareBlockUnderTestFilesInfo", "LedareChildBaselinesInfo", "LedareMatchingEvidenceInfo", "check_layout", "check_process", "effective_child_baselines", "effective_child_block_under_test_files", "effective_matching_evidence", "exposed_by", "format_child_forms")
load(":block_targets.bzl", "block_under_test_files_name", "checks_name", "electromigration_pool_name", "extraction_name", "layout_name", "lvs_report_name", "postlayout_pool_name", "schematic_circuit_name", "spec_pool_name")
load(":dependency_test.bzl", "no_dependency_test", "no_judging_test")
load(":layout_file.bzl", "layout_problem")
load(":listing.bzl", "ESTIMATE_KINDS", "LINE_BREAKS", "check_unsimulated", "unsimulated_arguments", "unsimulated_words")
load(":pdk.bzl", _PdkInfo = "PdkInfo", _PdkSetInfo = "PdkSetInfo", _ledare_pdk = "ledare_pdk", _ledare_pdk_render = "ledare_pdk_render")
load(":pdk_checks.bzl", "INVARIANT_CHECKS", "POOL_CHECK_SPECS")
load(":pool_answers.bzl", "POOL_ANSWERS_TOOL_ATTR", "planned_estimate_files", "pool_answers_action")
load(":proto_sets.bzl", "ProtoSetsInfo", "proto_sets")
load(":signoff_reports.bzl", "LedareReadingsInfo", "LedareSignoffReportsInfo", "signoff_report", "signoff_reports", "signoff_runs")
load(":signoff_test.bzl", "LedareSignoffArgumentsInfo", "signoff_arguments", "signoff_tree_arguments")
load(":single_cpu.bzl", "SINGLE_CPU_ENV", "single_cpu_action")
load(":values.bzl", "LedareValuesInfo")
load(":values_rule.bzl", "VALUES_ATTRS", "values_impl")
load(
    ":verification.bzl",
    "LedareVerificationInfo",
    _ledare_process_gradients = "ledare_process_gradients",
    _ledare_verification = "ledare_verification",
)

visibility("public")

# The fixed reason-file readers extracted from a block's or sweep's exceptions
# file: `spec` (mismatch and stress), `signoff` (sign-off checks and matching),
# and `table` (all estimates).
_ESTIMATE_REASON_READERS = ("signoff", "spec", "table")

# A PDK's compiled descriptor, models, answers and metadata (ledare/pdk.bzl).
PdkInfo = _PdkInfo
ledare_pdk = _ledare_pdk
ledare_pdk_render = _ledare_pdk_render

# A block's bench and the spec that its measurements are held to, a target
# that its `verification` names (ledare/verification.bzl).
ledare_verification = _ledare_verification

# Process gradients compiled and checked for readers outside a verification,
# as a bench's own tool (ledare/verification.bzl).
ledare_process_gradients = _ledare_process_gradients

# The module of a spec of data's class, whose reference names its file
# (ledare/spec/data_spec.py, `MODULE`).
_DATA_SPEC_MODULE = "ledare.spec.data_spec"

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
`ledare_exceptions`: its `name_facts`, which depends only on its PDKs (or its
base block's facts), so that a shared file's target can read every reader's
facts and `PdkInfo` map while each reader's extraction depends on the shared
target (decisions/signoff.md, "A check's accepted shortfalls and opt-outs live
in the target's exceptions file; ...").""",
    fields = {
        "exceptions": "The label of the exceptions that it names, a `.txtpb` file or a `ledare_exceptions` target, as a canonical string, or \"\" where it names none.",
        "has_layout": "Whether it has a layout.",
        "has_spec": "Whether it has a spec.",
        "known_pdks": "Sorted list of all PDK short names known to the target's block (`pdks` keys).",
        "label": "The target's label, beside its facts' (`<target>_facts`), which a `ledare_exceptions` compares with the label that it lists, so that an alias in the facts' place names no other target.",
        "pdks": "Dict from each process name in `processes` to its `PdkInfo`.",
        "processes": "The target's processes, a list of PDK names.",
        "target": "The target's name in its package, as a file's `target:` lines name it.",
        "unfinished": "The processes on which it is declared unfinished.",
    },
)

def _facts_impl(ctx):
    if ctx.attr.base_facts and ctx.attr.pdks:
        fail("%s: facts take either `base_facts` or `pdks`, not both" % ctx.label)
    if ctx.attr.base_facts:
        base = ctx.attr.base_facts[_FactsInfo]
        resolved_pdks = {}
        for pdk in ctx.attr.processes:
            if pdk not in base.pdks:
                base_label = "//%s:%s" % (base.label.package, base.label.name) if not base.label.repo_name else str(base.label)
                fail("%s: a variant's processes are its block's, and %s has no parameters on %s, only on %s" % (
                    ctx.label,
                    base_label,
                    pdk,
                    ", ".join(base.processes),
                ))
            resolved_pdks[pdk] = base.pdks[pdk]
        known_pdks = base.known_pdks
    elif ctx.attr.pdks:
        resolved_pdks = {}
        for pdk in ctx.attr.processes:
            if pdk not in ctx.attr.pdks:
                fail("%s: process %s is not in `pdks` (%s)" % (
                    ctx.label,
                    pdk,
                    ", ".join(sorted(ctx.attr.pdks)),
                ))
            pdk_info = ctx.attr.pdks[pdk][_PdkInfo]
            if pdk_info.name != pdk:
                fail("%s: pdks[%r] points to %s, whose pdk_name is %r, not %r" % (
                    ctx.label,
                    pdk,
                    pdk_info.label,
                    pdk_info.name,
                    pdk,
                ))
            resolved_pdks[pdk] = pdk_info
        known_pdks = sorted(ctx.attr.known_pdks) if ctx.attr.known_pdks else sorted(ctx.attr.pdks)
    else:
        fail("%s: facts need either `pdks` or `base_facts`" % ctx.label)

    validation = depset(transitive = [pdk_info.validation for pdk_info in resolved_pdks.values()])
    descriptors_args = _arguments_file(ctx, [
        "--pdk-descriptor=%s=%s" % (pdk, _rlocationpath(ctx, resolved_pdks[pdk].descriptor))
        for pdk in ctx.attr.processes
    ])
    return [
        DefaultInfo(
            files = depset([descriptors_args]),
            runfiles = ctx.runfiles(
                files = [descriptors_args] + [resolved_pdks[pdk].descriptor for pdk in ctx.attr.processes],
            ),
        ),
        _FactsInfo(
            label = ctx.label.same_package_label(ctx.attr.target),
            target = ctx.attr.target,
            processes = ctx.attr.processes,
            has_layout = ctx.attr.has_layout,
            has_spec = ctx.attr.has_spec,
            unfinished = ctx.attr.unfinished,
            exceptions = ctx.attr.exceptions,
            known_pdks = known_pdks,
            pdks = resolved_pdks,
        ),
        _PdkSetInfo(pdks = resolved_pdks),
        OutputGroupInfo(_validation = validation),
    ]

# A block's or a variant's facts (`_FactsInfo`), `name_facts`, which every
# block and variant declares, whether it names exceptions or not, so that a
# `ledare_exceptions` that lists it can tell that it names none, and so that
# variants, sweeps and `no_dependency_test` receive its `PdkInfo` map.
_facts = rule(
    implementation = _facts_impl,
    attrs = {
        "base_facts": attr.label(providers = [_FactsInfo]),
        "exceptions": attr.string(),
        "has_layout": attr.bool(mandatory = True),
        "has_spec": attr.bool(mandatory = True),
        "known_pdks": attr.string_list(),
        "pdks": attr.string_keyed_label_dict(providers = [_PdkInfo]),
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
        "reader_facts": "Dict from each reader's name to its `_FactsInfo`.",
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
    reader_facts = {}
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
        reader_facts[facts.target] = facts
    return [
        DefaultInfo(files = depset([src])),
        _SharedExceptionsInfo(file = src, readers = readers, reader_facts = reader_facts),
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
        "checks": "Dict from pdk to dict from check key to CheckExceptions binary File; empty without an exceptions file.",
        "effective_inputs": "Dict from pdk to reason-free EffectiveInputs binary File, of every target, empty files without an exceptions file.",
        "electromigration_opt_out": "CheckExceptions binary File holding only whether electromigration opts out; None without an exceptions file.",
        "estimate_reasons": "Dict from pdk to dict from a reader (`signoff`, `spec`, `table`) to EstimateReasons binary File; empty without an exceptions file.",
        "estimates": "Dict from pdk to dict from a kind of `ESTIMATE_KINDS` to TakenEstimates binary File, of every target, empty files without an exceptions file.",
        "guidelines": "Dict from pdk to GuidelineDeclines binary File; empty without an exceptions file.",
        "inheritable_effective_inputs": "Dict from pdk to reason-free EffectiveInputs binary File with empty `unchecked`, of every target, empty files without an exceptions file.",
        "pdks": "Dict from each process name to its `PdkInfo`, forwarded from the target's facts.",
        "transient_figures": "Dict from pdk to TransientFigures binary File; empty without an exceptions file.",
        "validation": "Depset of File(s) produced by extraction and PDK validation, wired into `_validation`.",
    },
)

def _estimate_files(ctx, processes):
    """The files of what a target takes of each kind of estimate.

    `<name>/<pdk>/<kind>_estimates.binpb` of each of `processes` and
    `ESTIMATE_KINDS`, at the same path whether or not the target has an
    exceptions file, so that what a simulation reads changes neither its
    path nor its bytes when the target gains its first.
    """
    return {
        pdk: {
            kind: ctx.actions.declare_file("%s/%s/%s_estimates.binpb" % (ctx.label.name, pdk, kind))
            for kind in ESTIMATE_KINDS
        }
        for pdk in processes
    }

def _effective_inputs_files(ctx, processes):
    """The reason-free files of a target's effective inputs and their inheritable copy.

    Declared at `<name>/<pdk>/effective_inputs.binpb` and
    `<name>/<pdk>/inheritable_effective_inputs.binpb` whether or not the target
    has an exceptions file.
    """
    effective = {
        pdk: ctx.actions.declare_file("%s/%s/effective_inputs.binpb" % (ctx.label.name, pdk))
        for pdk in processes
    }
    inheritable = {
        pdk: ctx.actions.declare_file("%s/%s/inheritable_effective_inputs.binpb" % (ctx.label.name, pdk))
        for pdk in processes
    }
    return effective, inheritable

def _exceptions_extract_impl(ctx):
    facts = ctx.attr.facts[_FactsInfo]
    facts_validation = depset(transitive = [pdk_info.validation for pdk_info in facts.pdks.values()])
    estimates_out = _estimate_files(ctx, facts.processes)
    effective_inputs_out, inheritable_effective_inputs_out = _effective_inputs_files(ctx, facts.processes)
    if not ctx.attr.exceptions:
        # A target that names no exceptions takes none of Ledare's
        # estimates and has no effective inputs: its files of them are empty,
        # the bytes of empty `TakenEstimates` and `EffectiveInputs`, which the
        # extraction writes too of a file that states none.
        empty = (
            [found for by_kind in estimates_out.values() for found in by_kind.values()] +
            list(effective_inputs_out.values()) +
            list(inheritable_effective_inputs_out.values())
        )
        for found in empty:
            ctx.actions.write(found, "")
        return [
            DefaultInfo(files = depset(empty)),
            _ExceptionsInfo(
                checks = {},
                effective_inputs = effective_inputs_out,
                electromigration_opt_out = None,
                estimate_reasons = {},
                estimates = estimates_out,
                guidelines = {},
                inheritable_effective_inputs = inheritable_effective_inputs_out,
                pdks = facts.pdks,
                transient_figures = {},
                validation = facts_validation,
            ),
            OutputGroupInfo(_validation = facts_validation),
        ]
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
        reader_facts_list = [shared.reader_facts[reader] for reader in sorted(shared.reader_facts)]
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
        reader_facts_list = [facts]
    checks_out = {}
    guidelines_out = {}
    transient_figures_out = {}
    reasons_out = {}
    outputs = []
    declared_paths = {}

    def _record_output(out, role):
        if out.path in declared_paths:
            fail("%s: exceptions output path %r collides between %s and %s" % (
                ctx.label,
                out.path,
                declared_paths[out.path],
                role,
            ))
        declared_paths[out.path] = role
        outputs.append(out)

    raw_args = [
        "--file=" + source_file.path,
        "--target=" + facts.target,
    ]
    for reader in readers:
        raw_args.append("--reader=" + reader)
    known_pdks = {}
    for rf in reader_facts_list:
        for pdk in rf.known_pdks:
            known_pdks[pdk] = True
    for pdk in sorted(known_pdks):
        raw_args.append("--known-pdk=" + pdk)
    for pdk in facts.unfinished:
        raw_args.append("--unfinished=" + pdk)
    list_inputs = []
    seen_lists = {}
    for rf in reader_facts_list:
        for pdk in rf.processes:
            pdk_info = rf.pdks[pdk]
            list_file = pdk_info.list
            raw_args.append("--list=%s|%s|%s" % (rf.target, pdk, list_file.path))
            if list_file not in seen_lists:
                seen_lists[list_file] = True
                list_inputs.append(list_file)
    has_em_opt_out = False
    for pdk in facts.processes:
        pdk_info = facts.pdks[pdk]
        check_names = sorted(
            list(INVARIANT_CHECKS) + [c.key for c in pdk_info.checks if c.kind == "tool"],
        )
        if any([
            c.key == "electromigration" and c.kind == "tool" and c.opt_out and not c.opt_out_follows
            for c in pdk_info.checks
        ]) or any([pool.opt_out_key == "electromigration" for pool in pdk_info.pools]):
            has_em_opt_out = True
        by_check = {}
        for check_name in check_names:
            out = ctx.actions.declare_file("%s/%s/%s.binpb" % (ctx.label.name, pdk, check_name))
            by_check[check_name] = out
            _record_output(out, "check %r on %s" % (check_name, pdk))
            raw_args.append("--out-check=%s|%s|%s" % (pdk, check_name, out.path))
        checks_out[pdk] = by_check
        guide_out = ctx.actions.declare_file("%s/%s/guidelines.binpb" % (ctx.label.name, pdk))
        guidelines_out[pdk] = guide_out
        _record_output(guide_out, "guidelines on %s" % pdk)
        raw_args.append("--out-guidelines=%s|%s" % (pdk, guide_out.path))
        tf_out = ctx.actions.declare_file("%s/%s/transient_figures.binpb" % (ctx.label.name, pdk))
        transient_figures_out[pdk] = tf_out
        _record_output(tf_out, "transient_figures on %s" % pdk)
        raw_args.append("--out-transient-figures=%s|%s" % (pdk, tf_out.path))
        for kind, found in sorted(estimates_out[pdk].items()):
            _record_output(found, "estimates %r on %s" % (kind, pdk))
            raw_args.append("--out-estimates=%s|%s|%s" % (pdk, kind, found.path))
        reasons_out[pdk] = {}
        for reader in _ESTIMATE_REASON_READERS:
            found = ctx.actions.declare_file("%s/%s/estimates_%s.binpb" % (ctx.label.name, pdk, reader))
            reasons_out[pdk][reader] = found
            _record_output(found, "estimate reasons %r on %s" % (reader, pdk))
            raw_args.append("--out-estimate-reasons=%s|%s|%s" % (pdk, reader, found.path))
        eff_out = effective_inputs_out[pdk]
        _record_output(eff_out, "effective_inputs on %s" % pdk)
        raw_args.append("--out-effective-inputs=%s|%s" % (pdk, eff_out.path))
        inh_out = inheritable_effective_inputs_out[pdk]
        _record_output(inh_out, "inheritable_effective_inputs on %s" % pdk)
        raw_args.append("--out-inheritable-effective-inputs=%s|%s" % (pdk, inh_out.path))
    opt_out = None
    if has_em_opt_out:
        opt_out = ctx.actions.declare_file("%s/electromigration_opt_out.binpb" % ctx.label.name)
        _record_output(opt_out, "electromigration opt-out")
        raw_args.append("--out-opt-out=electromigration|" + opt_out.path)
    action_args = ctx.actions.args()
    action_args.use_param_file("@%s", use_always = True)
    action_args.set_param_file_format("multiline")
    action_args.add_all(raw_args)
    single_cpu_action(
        ctx,
        runner = ctx.attr._extract[DefaultInfo].files_to_run,
        args = [action_args],
        inputs = [source_file] + list_inputs,
        outputs = outputs,
        mnemonic = "LedareExceptions",
        progress_message = "Extracting exceptions for %{label}",
    )
    validation = depset([opt_out] if opt_out else outputs[:1], transitive = [facts_validation])
    return [
        DefaultInfo(files = depset(outputs)),
        _ExceptionsInfo(
            checks = checks_out,
            effective_inputs = effective_inputs_out,
            electromigration_opt_out = opt_out,
            estimate_reasons = reasons_out,
            estimates = estimates_out,
            guidelines = guidelines_out,
            inheritable_effective_inputs = inheritable_effective_inputs_out,
            pdks = facts.pdks,
            transient_figures = transient_figures_out,
            validation = validation,
        ),
        OutputGroupInfo(_validation = validation),
    ]

# A target's extraction of its exceptions file, `name_exceptions_extract`,
# which validates the file against every target that reads it and writes this
# target's entries, per process and check, and what it takes of Ledare's
# estimates, per process and kind, without reasons, and per process and
# reader, with them. Every block and variant has one, of no file where it
# names none, which writes empty files of the kinds of estimates alone, so
# that the paths of what a simulation reads don't depend on whether it has
# an exceptions file (proposals/done/symbolic_block_macros.md, "Exceptions").
_exceptions_extract = rule(
    implementation = _exceptions_extract_impl,
    attrs = {
        # The exceptions that the target names: a `.txtpb` source file, which
        # it alone reads, or a `ledare_exceptions` target; none where it
        # names none.
        "exceptions": attr.label(allow_single_file = [".txtpb"]),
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
    doc = """A block's cells, optional published physical interfaces, and optional
producer-generated interface identity expectations on each process on which it
has a layout, as its layout actions drew and validated them, which its
`name_cells` gathers from its `name_<pdk>_gds` (LedareCellsInfo), for the layout
actions of the blocks that place it (`_children_cells`). Keyed by canonical
repository-qualified `label` so cross-repository blocks never collide.""",
    fields = {
        "block": "The block's label, as its LedareBlockInfo's `block`.",
        "cells": """Dict from each of the block's processes to the File of
its cells there, a binary Library; empty for a block without a layout.""",
        "interface_identities": """Dict from each of the block's processes to
the File of its producer-generated ExpectedInterfaceIdentity there, or None for
a legacy layout without checked interface declarations; has the exact same PDK
keys as `cells` (empty for a block without a layout).""",
        "label": "The canonical repository-qualified Label of this block or variant.",
        "physical_interfaces": """Dict from each of the block's processes to
the File of its published PhysicalInterface there, or None for a legacy layout
without checked interface declarations; has the exact same PDK keys as `cells`
(empty for a block without a layout).""",
    },
)

def _output_group_validation(target):
    """The `_validation` depset of `target`, or None."""
    if OutputGroupInfo in target and hasattr(target[OutputGroupInfo], "_validation"):
        return target[OutputGroupInfo]._validation
    return None

def _block_cells_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    found = [target[LedareCellsInfo] for target in ctx.attr.gds]
    cells_map = {cells.pdk: cells.cells for cells in found}
    interfaces_map = {cells.pdk: cells.physical_interface for cells in found}
    identities_map = {cells.pdk: cells.interface_identity for cells in found}
    for pdk_key in cells_map:
        if interfaces_map[pdk_key] == None or identities_map[pdk_key] == None:
            fail("%s: PDK %s must publish both physical_interface (%r) and interface_identity (%r)" % (
                info.label,
                pdk_key,
                interfaces_map[pdk_key],
                identities_map[pdk_key],
            ))
    validations = [
        v
        for v in [_output_group_validation(ctx.attr.block)] + [
            _output_group_validation(target)
            for target in ctx.attr.gds
        ]
        if v
    ]
    providers = [_BlockCellsInfo(
        block = info.block,
        cells = cells_map,
        interface_identities = identities_map,
        label = info.label,
        physical_interfaces = interfaces_map,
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
        "bindings": "The File of the span-free SchematicBindings (`name_<pdk>_bindings.binpb`), or None.",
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
        "bindings": "Dict from each of the block's processes to the File of its span-free SchematicBindings there.",
        "block": "The block's label, as its LedareBlockInfo's `block`.",
        "circuits": """Dict from each of the block's processes to the File
of its circuit there, a binary Package.""",
        "label": "The canonical repository-qualified Label of this block or variant.",
        "symbols": """Dict from each of the block's processes to the File
of its schematic Symbol there (for `.schi` and `.schi.star` blocks; empty
otherwise). Never carries `scene`, so editing a child's internal drawing does
not rebuild a parent.""",
    },
)

def _block_circuits_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    found = [target[_SchematicCircuitInfo] for target in ctx.attr.circuits]
    return [_BlockCircuitsInfo(
        bindings = {circuit.pdk: circuit.bindings for circuit in found if circuit.bindings},
        block = info.block,
        circuits = {circuit.pdk: circuit.circuit for circuit in found},
        label = info.label,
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

def _block_under_test_files_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    if (ctx.attr.schematic_pools or ctx.attr.extracted_pools) and not info.spec:
        fail("%s: %s has no spec, so it has no block-under-test files" % (ctx.label, info.block))
    if ctx.attr.extracted_pools and not info.layout:
        check_layout(info)
    for pdk in ctx.attr.schematic_pools:
        check_process(info, pdk)
    for pdk in ctx.attr.extracted_pools:
        check_process(info, pdk)
    schematic = {
        pdk: ctx.attr.schematic_pools[pdk][RunnerPoolInfo].block_under_test
        for pdk in info.processes
        if pdk in ctx.attr.schematic_pools
    }

    # The full extraction, whatever the target's `pex` gives its own
    # simulations: a parent that simulates it as extracted says so itself.
    extracted = {
        pdk: ctx.attr.extracted_pools[pdk][RunnerPoolInfo].unspliced_block_under_test
        for pdk in info.processes
        if pdk in ctx.attr.extracted_pools
    }
    ordered_children = effective_child_block_under_test_files(
        ctx.label,
        info,
        ctx.attr.base,
        ctx.attr.children,
    )
    own_files = [schematic[pdk] for pdk in info.processes if pdk in schematic] + [
        extracted[pdk]
        for pdk in info.processes
        if pdk in extracted
    ]
    output_groups = {
        "extracted": depset(extracted.values()),
        "schematic": depset(schematic.values()),
    }
    validation = _output_group_validation(ctx.attr.block)
    if validation:
        output_groups["_validation"] = validation
    return [
        DefaultInfo(files = depset(own_files)),
        LedareBlockUnderTestFilesInfo(
            block = info.block,
            carries_forms = getattr(info, "carries_forms", False),
            children = ordered_children,
            extracted = extracted,
            has_layout = bool(info.layout),
            has_spec = bool(info.spec),
            label = info.label,
            processes = info.processes,
            schematic = schematic,
        ),
        OutputGroupInfo(**output_groups),
    ]

# A block's or variant's `BlockUnderTest` files on each of its processes,
# `name_block_under_test_files`, gathered from its spec checks' pools
# (`RunnerPoolInfo.unspliced_block_under_test`) along with its effective children's
# `LedareBlockUnderTestFilesInfo` providers (inherited from `base` for a variant,
# overlaid with its own `children`), for parents that simulate a child in a
# stated form. Every block and variant has one (testonly, manual, with the
# block's visibility, as `name_cells` has), with empty dicts where it has no
# spec or no layout, so that a parent never names a target that its child
# doesn't have.
_block_under_test_files = rule(
    implementation = _block_under_test_files_impl,
    attrs = {
        # For a variant, its base block's `<base>_block_under_test_files`, from
        # which it inherits the block's children's providers; None for a block.
        "base": attr.label(providers = [LedareBlockUnderTestFilesInfo]),
        # The block's `name` (`name_library` for an unfinished block or one
        # without a spec), whose LedareBlockInfo names it and its children.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The target's own declared children's `<child>_block_under_test_files`,
        # keyed by parameter field.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockUnderTestFilesInfo]),
        # Its `name_<pdk>_postlayout_simulations` by process, when the target
        # has both a spec and a layout.
        "extracted_pools": attr.string_keyed_label_dict(providers = [RunnerPoolInfo]),
        # Its `name_<pdk>_simulations` by process, when the target has a spec.
        "schematic_pools": attr.string_keyed_label_dict(providers = [RunnerPoolInfo]),
    },
)

def _child_baselines_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    has_layout = bool(info.layout)
    reports = None
    if has_layout:
        if ctx.attr.reports == None:
            fail("%s: %s has a layout, so child_baselines requires `reports`" % (ctx.label, info.block))
        reports = ctx.attr.reports[LedareSignoffReportsInfo]
        if reports.circuit_only:
            fail("%s: %s has a layout, so child_baselines refuses circuit-only reports" % (ctx.label, info.block))
        if reports.pdk != pdk:
            fail("%s: reports are on %s, not %s" % (ctx.label, reports.pdk, pdk))
    elif ctx.attr.reports != None:
        fail("%s: %s has no layout, so child_baselines takes no `reports`" % (ctx.label, info.block))

    args_info = ctx.attr.arguments[LedareSignoffArgumentsInfo]
    if args_info.pdk != pdk:
        fail("%s: signoff arguments are on %s, not %s" % (ctx.label, args_info.pdk, pdk))
    if args_info.circuit_only != (not has_layout):
        fail("%s: signoff arguments circuit_only=%s disagrees with has_layout=%s for %s" % (
            ctx.label,
            args_info.circuit_only,
            has_layout,
            info.block,
        ))
    if args_info.label != info.label:
        fail("%s: signoff arguments are %s's, not %s's" % (ctx.label, args_info.label, info.label))

    ordered_children = effective_child_baselines(
        ctx.label,
        info,
        ctx.attr.base,
        ctx.attr.children,
        pdk,
    )
    effective_inputs = info.effective_inputs[pdk]
    providers = [
        DefaultInfo(files = depset([effective_inputs])),
        LedareChildBaselinesInfo(
            arguments = struct(
                file = args_info.file,
                runfiles = ctx.attr.arguments[DefaultInfo].default_runfiles,
            ),
            block = info.block,
            children = ordered_children,
            effective_inputs = effective_inputs,
            has_layout = has_layout,
            label = info.label,
            pdk = pdk,
            reports = reports,
        ),
    ]
    validation = _output_group_validation(ctx.attr.block)
    if validation:
        providers.append(OutputGroupInfo(_validation = validation))
    return providers

# A block's or variant's per-PDK sign-off baseline inputs and effective
# children's `LedareChildBaselinesInfo` providers (`name_<pdk>_child_baselines`):
# carries `effective_inputs`, `reports` (None for layoutless targets), its own
# sign-off `arguments` (for `name_<pdk>_signoff_tree`), and its merged
# `children` (for a variant, inherited from `base` and overlaid with `children`).
# Every block and variant has one per process (testonly, manual, with the
# block's visibility, as `name_cells` and `name_block_under_test_files` have).
_child_baselines = rule(
    implementation = _child_baselines_impl,
    attrs = {
        # The target's own `name_<pdk>_signoff_arguments` (laid-out) or
        # `name_<pdk>_circuit_signoff_arguments` (layoutless).
        "arguments": attr.label(mandatory = True, providers = [LedareSignoffArgumentsInfo]),
        # For a variant, its base block's `<base>_<pdk>_child_baselines`; None
        # for a block.
        "base": attr.label(providers = [LedareChildBaselinesInfo]),
        # The block's `name` (`name_library` for an unfinished block or one
        # without a spec), whose LedareBlockInfo names it and its children.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The target's own declared children's `<child>_<pdk>_child_baselines`,
        # keyed by parameter field.
        "children": attr.string_keyed_label_dict(providers = [LedareChildBaselinesInfo]),
        "pdk": attr.string(mandatory = True),
        # The target's `name_<pdk>_signoff_reports` when laid out; None when
        # layoutless (layoutless targets give no inheritance baseline).
        "reports": attr.label(providers = [LedareSignoffReportsInfo]),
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
    drawn = {found.label: found.cells for found in [target[_BlockCellsInfo] for target in cells]}
    drawn_interfaces = {found.label: found.physical_interfaces for found in [target[_BlockCellsInfo] for target in cells]}
    drawn_identities = {found.label: found.interface_identities for found in [target[_BlockCellsInfo] for target in cells]}
    built = {found.label: found.circuits for found in [target[_BlockCircuitsInfo] for target in circuits]}
    built_symbols = {found.label: found.symbols for found in [target[_BlockCircuitsInfo] for target in circuits]}
    children = {}
    for field, target in targets.items():
        info = target[LedareBlockInfo]
        child_cells = drawn.get(info.label, {})
        child_interfaces = drawn_interfaces.get(info.label, {})
        child_identities = drawn_identities.get(info.label, {})
        cell_keys = sorted(child_cells.keys())
        if cell_keys != sorted(child_interfaces.keys()) or cell_keys != sorted(child_identities.keys()):
            fail("%s: child `%s` has mismatched PDK keys (cells=%r, physical_interfaces=%r, interface_identities=%r)" % (
                info.label,
                field,
                cell_keys,
                sorted(child_interfaces.keys()),
                sorted(child_identities.keys()),
            ))
        for pdk_key in cell_keys:
            if child_interfaces[pdk_key] == None or child_identities[pdk_key] == None:
                fail("%s: child `%s` on %s must publish both physical_interface and interface_identity" % (
                    info.label,
                    field,
                    pdk_key,
                ))
        children[field] = struct(
            info = info,
            cells = child_cells,
            physical_interfaces = child_interfaces,
            interface_identities = child_identities,
            circuits = built.get(info.label, {}),
            symbols = built_symbols.get(info.label, {}),
        )
    return children

def _child_arguments(children, pdk, path, prefix = "", uses = False, cooler_exempt = False, generators = True):
    """The `--child` arguments of `children` on `pdk`, and their files.

    Each is `--child=<field>|<label>|<generator file>|<path>`, which
    ledare/child.py reads, or the generator's identity file in its place
    without `generators`, after `prefix`; with `uses`, each followed by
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
        which `files` then holds and `--child` names; else `--child` names
        each child's generator's identity file, which `files` holds
        (`generator_identity_action` in
        ledare/schematic/procedural/script.bzl), as the pool's readings, a
        Rust program that builds no block, compare their bytes, so that two
        blocks of one generator are one to it and an edit of a child's
        schematic that changes no circuit reruns none of them.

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
        named = child.generator if generators else child.generator_identity
        args.append("--child=%s%s|%s|%s|%s" % (prefix, field, child.block, path(named), path(file)))
        files += [named, file]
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
    which fails to build. And a variant that has a layout, as it states
    (`layout`, the rules' `layoutless`), draws its block's, so its block
    must have one; a variant without one, `layout = False`, is of a block
    with a layout or without. Its block is no variant that a sweep made
    (`_swept_base`). Each rule that builds a variant's files from its
    block calls this first, and every target of the variant reads those
    files.

    Args:
      ctx: The rule's context, whose `block` is the variant's block, and
        `layoutless` whether the variant states that it has no layout.
      pdk: The process.

    Returns:
      The block's LedareBlockInfo.
    """
    info = ctx.attr.block[LedareBlockInfo]
    _swept_base(ctx.label, info)
    if not info.spec:
        fail("%s has no spec, which nothing could judge a variant of it by, so it has no variants" % info.block)
    if pdk not in info.processes:
        fail("%s: a variant's processes are its block's, and %s has no parameters on %s, only on %s" % (ctx.label, info.block, pdk, ", ".join(info.processes)))

    # Whether the variant has a layout decides which targets it has, which
    # its macro chose when BUILD files loaded and can't read of a block in
    # another package, so a variant states it: one with a layout draws its
    # block's, which it can't of a block without one. One without a layout
    # may be of a block with one, a model of it at other sizes, whose
    # checks are those of a target without a layout.
    if not ctx.attr.layoutless and not info.layout:
        fail("%s: the variant's block %s has no layout, so the variant has none to draw or check: state `layout = False` in its ledare_variant, or of a sweep's variant in its ledare_sweep" % (ctx.attr.source, info.block))
    if getattr(info, "carries_forms", False):
        if getattr(ctx.attr, "sweep", ""):
            fail("%s: %s carries child_forms (%s), and ledare_sweep of a target that carries child_forms isn't supported yet" % (
                ctx.attr.sweep,
                info.block,
                format_child_forms(info.child_forms),
            ))
        if not getattr(ctx.attr, "child_forms_stated", False):
            fail("%s: its block %s carries child_forms (%s), which a variant doesn't inherit: state `child_forms` explicitly (each field again, or `child_forms = {}` for none)" % (
                ctx.attr.source,
                info.block,
                format_child_forms(info.child_forms),
            ))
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
        "origins": "Where its values are from, for `_parameters_view` (`_origins`).",
        "source_short_path": "The original input's `short_path`, for provenance labels and diagnostics without making the `.txtpb` a downstream action input.",
    },
)

_BuiltProtoInfo = provider(
    doc = "Stage-1 raw input metadata carried by `_block_parameters` and `_block_requirements` for `_parameters_view`.",
    fields = {
        "origins": "Where the raw input's values are from (`_origins`), or None without one.",
        "raw_file": "The compiled raw `.binpb` File, or None.",
        "raw_short_path": "The original raw input's `short_path`, or None.",
    },
)

def _origins(src, compiled, short_path):
    """Where a block's or a variant's raw file's values are from, for its view.

    A file that `ledare_values` wrote is from that target's own file and its
    dict, which its LedareValuesInfo names, and the view tells a value of the
    one from the other's, as it would a file's from a dict that the BUILD
    file states; any other file is the file itself.

    Args:
      src: The raw input's target.
      compiled: Its File in binary.
      short_path: The raw input's path, as written.

    Returns:
      A struct of `file`, the File of what is a file's, or None; `short_path`,
      its path as written, or None; and `json`, the dict, or "".
    """
    if LedareValuesInfo in src:
        found = src[LedareValuesInfo]
        return struct(file = found.file, short_path = found.file_path, json = found.values)
    return struct(file = compiled, short_path = short_path, json = "")

def _merge_child_arguments(children, pdk):
    """The `--child` arguments, input files and descriptor sets for `merge_parameters`.

    Each child is passed as `<field>|<target>|<child_parameters_message>|<child.binpb>`.
    """
    args = []
    files = []
    descriptors = []
    for field, found in children.items():
        child = found.info
        check_process(child, pdk)
        file = child.parameters_files[pdk]
        args.append("--child=%s|%s|%s|%s" % (field, child.block, child.script.parameters_message, file.path))
        files.append(file)
        descriptors.append(child.script.descriptors)
    return struct(args = args, files = files, descriptors = descriptors)

def _check_values_pdk(ctx, target, pdk):
    """Refuse a `ledare_values` target whose process differs from `pdk`."""
    if pdk and LedareValuesInfo in target and target[LedareValuesInfo].pdk != pdk:
        fail("%s: %s holds values for %s, not %s" % (
            ctx.label,
            target.label,
            target[LedareValuesInfo].pdk,
            pdk,
        ))

def _stage1_input(ctx, message, descriptor_sets):
    """Resolves the optional Stage-1 raw binary input for `_block_parameters` / `_block_requirements`."""
    if ctx.attr.file_binary and ctx.file.file:
        fail("%s takes `file_binary` or `file`, not both" % ctx.label)
    if ctx.attr.file_binary:
        fb = ctx.attr.file_binary[_BlockProtoBinaryInfo]
        return fb.file, fb.source_short_path, fb.origins
    if ctx.file.file:
        _check_values_pdk(ctx, ctx.attr.file, ctx.attr.pdk)
        src = ctx.file.file
        if src.extension == "binpb":
            return src, src.short_path, _origins(ctx.attr.file, src, src.short_path)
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
        return compiled, src.short_path, _origins(ctx.attr.file, compiled, src.short_path)
    return None, None, None

def _refuse_unstated_form_child(target, field, child_info, is_variant, layoutless):
    """Fails with a targeted diagnostic when an effective child carries `child_forms` and is not stated."""
    carried = format_child_forms(child_info.child_forms)
    if not is_variant:
        fail("%s: child `%s` (%s) carries child_forms (%s), which a ledare_block cannot state (only a layoutless ledare_variant may state child_forms as \"schematic\"): name a plain child target that carries no forms, or use a layoutless ledare_variant" % (
            target,
            field,
            child_info.block,
            carried,
        ))
    if not layoutless:
        fail("%s: child `%s` (%s) carries child_forms (%s), which a variant with a layout cannot state (only a layoutless ledare_variant may state child_forms as \"schematic\"): name a plain child target that carries no forms, or state `layout = False` and `child_forms`" % (
            target,
            field,
            child_info.block,
            carried,
        ))
    fail("%s: child `%s` (%s) carries child_forms (%s), which must be stated explicitly by its parent: state `\"%s\": \"schematic\"` in `child_forms`, or name a plain child target that carries no forms" % (
        target,
        field,
        child_info.block,
        carried,
        field,
    ))

def _check_extracted_child_form(target, field, child_info, processes):
    """Checks that a child stated as `"extracted"` has parameters, layout, and spec on every process."""
    for pdk in processes:
        if pdk not in child_info.processes:
            fail("%s: child_forms states \"extracted\" for child `%s` (%s), which has no parameters on %s (only on %s)" % (
                target,
                field,
                child_info.block,
                pdk,
                ", ".join(child_info.processes),
            ))
        if getattr(child_info, "carries_forms", False):
            fail("%s: child_forms states \"extracted\" for child `%s` (%s) on %s, but %s carries child_forms (%s) and has no layout; state \"schematic\" instead, or name a laid-out child target" % (
                target,
                field,
                child_info.block,
                pdk,
                child_info.block,
                format_child_forms(child_info.child_forms),
            ))
        if not child_info.layout:
            fail("%s: child_forms states \"extracted\" for child `%s` (%s) on %s, but %s has no layout" % (
                target,
                field,
                child_info.block,
                pdk,
                child_info.block,
            ))
        if not child_info.spec:
            fail("%s: child_forms states \"extracted\" for child `%s` (%s) on %s, but %s has no spec" % (
                target,
                field,
                child_info.block,
                pdk,
                child_info.block,
            ))

def _check_schematic_child_form(target, field, child_info, processes):
    """Checks that a child stated as `"schematic"` carries forms and has parameters and spec on every process."""
    if not getattr(child_info, "carries_forms", False):
        fail("%s: child_forms states \"schematic\" for child `%s` (%s), which carries no child_forms: omit `%s` from child_forms, as a child without forms is already a plain schematic" % (
            target,
            field,
            child_info.block,
            field,
        ))
    for pdk in processes:
        if pdk not in child_info.processes:
            fail("%s: child_forms states \"schematic\" for child `%s` (%s), which has no parameters on %s (only on %s)" % (
                target,
                field,
                child_info.block,
                pdk,
                ", ".join(child_info.processes),
            ))
        if not child_info.spec:
            fail("%s: child_forms states \"schematic\" for child `%s` (%s) on %s, but %s has no spec" % (
                target,
                field,
                child_info.block,
                pdk,
                child_info.block,
            ))

def _check_child_forms(target, base_block, layoutless, processes, children, child_forms, is_variant = True):
    """Validates `child_forms` and form-carrying children against `children` and `processes`.

    Shared between `_block_parameters_impl` (which runs per process before
    `_merge_child_arguments` so child-form diagnostics are never masked by
    generic `check_process` errors) and `_block_impl`.
    """
    if child_forms:
        if not is_variant or not layoutless:
            fail("%s: child_forms is only valid on a ledare_variant with `layout = False`" % target)
        for field in sorted(child_forms):
            form = child_forms[field]
            if form not in CHILD_FORMS:
                fail("%s: child_forms states form %r for child `%s`, which isn't one of %s" % (
                    target,
                    form,
                    field,
                    ", ".join(["%r" % each for each in CHILD_FORMS]),
                ))
            if form == "reduced":
                fail("%s: child_forms states form \"reduced\" for child `%s`, which isn't implemented yet" % (
                    target,
                    field,
                ))
            if field not in children:
                fail("%s: child_forms names unknown child field `%s`; %s's children are %s" % (
                    target,
                    field,
                    base_block,
                    ", ".join(["`%s`" % each for each in children]) or "none",
                ))
            child_info = children[field].info
            if form == "schematic":
                _check_schematic_child_form(target, field, child_info, processes)
            elif form == "extracted":
                _check_extracted_child_form(target, field, child_info, processes)
    for field, child in children.items():
        if getattr(child.info, "carries_forms", False):
            stated = child_forms.get(field)
            if stated == "schematic":
                if not is_variant or not layoutless:
                    _refuse_unstated_form_child(target, field, child.info, is_variant, layoutless)
                continue
            if stated == "extracted":
                fail("%s: child `%s` (%s) carries child_forms (%s), so it has no layout and cannot be simulated as \"extracted\"" % (
                    target,
                    field,
                    child.info.block,
                    format_child_forms(child.info.child_forms),
                ))
            _refuse_unstated_form_child(target, field, child.info, is_variant, layoutless)

def _child_variants(target, base, children, sweep, layoutless, cells = [], circuits = [], child_forms = {}, processes = []):
    """A variant's children: its block's, with its own in place of some.

    Of `ledare_variant`'s `children`, each checked. A variant's child in a field is its block's child there at other
    parameters: a block or a variant of the same code, whose generator file
    is the block's child's, with a spec, as a child that nothing can judge
    can't be used, and with a layout where the variant has one, which places
    its cell; and no variant that another sweep made (`_swept_children`), as
    a sweep's parent variant places its own child variants alone.

    Args:
      target: What errors name, the variant or its target.
      base: The LedareBlockInfo of the variant's block.
      children: Dict from a field of the block's children to the target of
        the variant's child there, a block's or a variant's `name`.
      sweep: The label of the sweep that made the variant, or "".
      layoutless: Whether the variant has no layout.
      cells: The `name_cells` of the variant's children, for a variant with
        a layout, which its layout's action places (`_children_of`).
      circuits: Their `name_schematic_circuits`.
      child_forms: Optional stated `child_forms` dict so a child override
        stated as `"extracted"` or `"schematic"` (or carrying forms unstated)
        reports the child-form diagnostic naming the child field and process
        before generic checks mask it.
      processes: Processes checked for `child_forms`, when non-empty.

    Returns:
      Dict from each field of the block's children to its child, as
      `_children_of` gives it, in the block's order: the block's, and the
      variant's in their places.
    """
    _swept_children(target, children, sweep)
    found = dict(base.children)
    for field, child in _children_of(children, cells, circuits).items():
        if field not in base.children:
            fail("%s: its child in `%s`, %s, is in place of none of its block's: %s's children are in %s" % (
                target,
                field,
                child.info.block,
                base.block,
                ", ".join(["`%s`" % each for each in base.children]) or "no field",
            ))
        replaced = base.children[field].info
        if child.info.generator != replaced.generator:
            fail("%s: its child in `%s`, %s, isn't of the code of its block's child there, %s: a variant's child is that child at other parameters, a variant of it or of its block" % (
                target,
                field,
                child.info.block,
                replaced.block,
            ))
        stated = child_forms.get(field)
        if stated and not layoutless:
            fail("%s: child_forms is only valid on a ledare_variant with `layout = False`" % target)
        if stated == "extracted" and processes:
            _check_extracted_child_form(target, field, child.info, processes)
        elif stated == "schematic" and processes:
            _check_schematic_child_form(target, field, child.info, processes)
        elif getattr(child.info, "carries_forms", False) and stated != "schematic":
            _refuse_unstated_form_child(target, field, child.info, True, layoutless)
        if not child.info.spec:
            fail("%s: its child in `%s`, %s, has no spec, so nothing can judge it, and no other block can use it until it has one" % (target, field, child.info.block))
        if not layoutless and not child.info.layout:
            fail("%s: the variant has a layout, but its child in `%s`, %s, has none, so its layout would place a cell that no test of the child's draws" % (target, field, child.info.block))
        found[field] = child
    return found

def _block_parameters_impl(ctx):
    pdk = ctx.attr.pdk
    out = ctx.outputs.out or ctx.actions.declare_file(ctx.label.name + ".binpb")
    inputs = []

    # The sweep that made the variant (`_sweep_parameters`), or "" for every
    # other block and variant (`_block_parameters`, which has no `sweep`).
    sweep = getattr(ctx.attr, "sweep", "")
    child_forms = dict(ctx.attr.child_forms)
    base_block = ctx.attr.source
    if ctx.attr.block:
        # A variant's: over its block's built binary parameters on the process,
        # with the block's message, descriptors and children from its
        # LedareBlockInfo, and its own children in place of some.
        if ctx.attr.message or ctx.file.descriptors:
            fail("%s: a variant's parameters take the message and descriptors from its block's LedareBlockInfo" % ctx.label)
        info = _variant_block(ctx, pdk)
        base_block = info.block
        children = _child_variants(
            ctx.label,
            info,
            ctx.attr.children,
            sweep,
            ctx.attr.layoutless,
            child_forms = child_forms,
            processes = [pdk],
        ) if ctx.attr.children else info.children
        message = info.script.parameters_message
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
        # the target that it names. A sweep's variant, which only
        # `ledare_sweep` makes, may set any field (the lead's decision 4 on
        # proposals/done/bazel_sweeps.md).
        exposed = exposed_by(info, ctx.label)
        if not sweep and exposed:
            variant.append("--exposed-by=" + exposed)

        # The fields of the block's that it clears before its own merge.
        variant += ["--clear=" + path for path in ctx.attr.clear]
    else:
        if not ctx.attr.message or not ctx.file.descriptors:
            fail("%s needs `message` and `descriptors` (or `block` for a variant)" % ctx.label)
        if ctx.attr.clear:
            fail("%s: only a variant's parameters clear fields of its block's, which `clear` names" % ctx.label)

        # No sweep's variant is a block's child (`_swept_children`).
        _swept_children(ctx.label, ctx.attr.children, sweep)

        # A child without a spec can't be judged, so nothing may use it,
        # also where its package names its `name_library`, which its `name`
        # refuses in its place.
        for field, target in ctx.attr.children.items():
            child = target[LedareBlockInfo]
            if getattr(child, "carries_forms", False):
                _refuse_unstated_form_child(ctx.attr.source, field, child, False, ctx.attr.layoutless)
            if not child.spec:
                fail("%s: its child in `%s`, %s, has no spec, so nothing can judge it, and no other block can use it until it has one" % (ctx.attr.source, field, child.block))

        # A parent with a layout places each child's cell, as the child's
        # own tests check it, so each child must have a layout.
        if not ctx.attr.layoutless:
            for field, target in ctx.attr.children.items():
                child = target[LedareBlockInfo]
                if not child.layout:
                    fail("%s: the parent has a layout, but its child in `%s`, %s, has none, so the parent's layout would place a cell that no test of the child's draws: give %s a layout (a variant has none with `layout = False`), or leave out the parent's" % (ctx.attr.source, field, child.block, child.block))
        children = _children_of(ctx.attr.children)
        message = ctx.attr.message
        own_descriptors = ctx.file.descriptors
        variant = []

    _check_child_forms(
        ctx.attr.source,
        base_block,
        ctx.attr.layoutless,
        [pdk],
        children,
        child_forms,
        is_variant = bool(ctx.attr.block),
    )
    passed = _merge_child_arguments(children, pdk)
    descriptor_sets = []
    seen_desc = {}
    for desc in [own_descriptors] + passed.descriptors:
        if desc.path not in seen_desc:
            seen_desc[desc.path] = True
            descriptor_sets.append(desc)

    raw_file, raw_short, origins = _stage1_input(ctx, message, descriptor_sets)
    arguments = ["--kind=parameters"] + [
        "--descriptor-set=" + d.path
        for d in descriptor_sets
    ] + [
        "--message=" + message,
        "--source=" + ctx.attr.source,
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
        _BuiltProtoInfo(raw_file = raw_file, raw_short_path = raw_short, origins = origins),
    ]

# A block's, parent's, or variant's parameters on a process, `<name>.binpb`
# (in `rules_for_tests` as `block_parameters`): deterministic binary proto
# built by `//ledare/params:merge_parameters` from its optional Stage-1
# compiled raw parameter file (`file_binary` or `file`), which may be one that
# `ledare_values` wrote from a dict (ledare/values.bzl), its optional base
# block (`block`, for a `ledare_variant`), and optional
# `children` filled in from each child's built `.binpb` parameters, a
# variant's own in place of some of its block's (`_child_variants`).
# Depending on the children's `name`s, it fails to build, with the reason,
# for an unfinished child or one without a spec, also as its `name_library`,
# for a child without parameters on the process, and for a child without a
# layout, where the parent has one; a variant's, for a block without a spec,
# without parameters on the process, or whose layout the variant misstates
# (`_variant_block`). `merge_parameters` fails if the parent's file sets a
# child's field, or a variant's a field that it may not set, or clears one
# that it may not (`clear`). In the runfiles of what has it in its `data`,
# as a genrule's outputs are.
_BLOCK_PARAMETERS_ATTRS = {
    # A variant's block, whose LedareBlockInfo gives the parameters that
    # the variant's merge over, the message, descriptors and children; or
    # else `message`, `descriptors`, and optional `children`.
    "block": attr.label(providers = [LedareBlockInfo]),
    # Dict from child field to stated form (`ledare_variant`'s `child_forms`),
    # validated here before `_merge_child_arguments` runs generic `check_process`.
    "child_forms": attr.string_dict(),
    # Whether the variant explicitly stated `child_forms` (including `{}`).
    "child_forms_stated": attr.bool(),
    # Dict from a field of the parent's parameters message to the target of
    # the child that fills it in, a block's `name`; a variant's, the
    # children that it puts in place of its block's there, each a block's
    # or a variant's `name`.
    "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
    # A variant's: the fields of its block's parameters that it clears
    # before its own merge over them, each a path of field names joined by
    # `.` (`ledare_variant`'s `clear`).
    "clear": attr.string_list(),
    # The block's compiled descriptor set (`name_parameters_descriptors`),
    # when not a variant.
    "descriptors": attr.label(allow_single_file = [".binpb"]),
    # Raw parameter file (`.txtpb` or `.binpb`), for standalone tests that
    # do not pre-compile Stage 1 via `file_binary`.
    "file": attr.label(allow_single_file = [".txtpb", ".binpb"]),
    # Stage-1 compiled raw parameter file (`name_<pdk>_parameters_file_binary`).
    "file_binary": attr.label(providers = [_BlockProtoBinaryInfo]),
    # Whether the parent, or the variant, has no layout: a parent with
    # one must have children with layouts, and a variant with one must be
    # of a block with one (`ledare_variant`'s `layout`).
    "layoutless": attr.bool(),
    # Full proto name of the parameters message, when not a variant.
    "message": attr.string(),
    # Optional explicit output label (`<name>.binpb`), so targets can be
    # referenced as `:<name>.binpb` as well as `:<name>`.
    "out": attr.output(),
    "pdk": attr.string(mandatory = True),
    # What errors name: the block/variant and the process.
    "source": attr.string(mandatory = True),
    "_binary_proto_compiler": BINARY_PROTO_COMPILER,
    "_merge_parameters": _MERGE_PARAMETERS,
}

_block_parameters = rule(
    implementation = _block_parameters_impl,
    attrs = _BLOCK_PARAMETERS_ATTRS,
)

# A sweep's variant's parameters on its process (`_sweep_variant`):
# `_block_parameters` with the label of the `ledare_sweep` that made the
# variant, `sweep`, so that they may set any field of the block's, and place
# the sweep's own child variants. A rule of its own, as `_sweep_block` is,
# so that `_block_parameters`, which `rules_for_tests` gives Ledare's tests,
# takes no `sweep` (decisions/blocks.md, "A sweep's variant is placed only by
# its own sweep's variants, ...").
_sweep_parameters = rule(
    implementation = _block_parameters_impl,
    attrs = dict(_BLOCK_PARAMETERS_ATTRS, **{
        # The label of the `ledare_sweep` that made the variant, as `str`
        # of a Label gives it, its repository's name included.
        "sweep": attr.string(mandatory = True),
    }),
)

# A sweep's variant's values on its process (`ledare_sweep`): `ledare_values`'
# rule with the label of the sweep that makes the variant, `sweep`, so that
# they may set any field of the block's parameters, where a variant outside
# its block's package sets only what the block exposes (values_rule.bzl). A
# rule of ledare.bzl's, private, as `_sweep_parameters` is.
_sweep_values = rule(
    implementation = values_impl,
    attrs = dict(VALUES_ATTRS, **{
        # The label of the `ledare_sweep` that makes the variant.
        "sweep": attr.string(mandatory = True),
    }),
)

def _block_proto_binary_impl(ctx):
    _check_values_pdk(ctx, ctx.attr.src, ctx.attr.pdk)
    if ctx.attr.block:
        info = _variant_block(ctx, ctx.attr.pdk)
        if ctx.attr.kind == "parameters":
            message = info.script.parameters_message
            descriptors = info.script.descriptors
        else:
            if not info.spec_data:
                fail("%s: %s has no verification, so it has no requirements message" % (ctx.label, info.block))
            message = info.spec_data.requirements_message
            descriptors = info.spec_data.descriptors
    elif ctx.attr.kind == "parameters":
        message = ctx.attr.message
        descriptors = ctx.file.descriptors
    else:
        data = ctx.attr.verification[LedareVerificationInfo].data
        message = data.requirements_message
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
            origins = _origins(ctx.attr.src, ctx.outputs.out, src.short_path),
            source_short_path = src.short_path,
        ),
    ]

# Stage-1 compiler for a block's or variant's raw `parameters_files` /
# `requirements_files` `.txtpb` overlay to deterministic `.binpb` via
# `tools/proto/binary_proto.bzl` (with `allow_partial = True` and
# `allow_extensions = True`); passes through `.binpb` inputs via symlink, as
# the files that `ledare_values` writes, whose origins it gives the view.
_block_proto_binary = rule(
    implementation = _block_proto_binary_impl,
    attrs = {
        "allow_extensions": attr.bool(default = True),
        "allow_partial": attr.bool(default = True),
        # For a variant: the base block's target (`LedareBlockInfo`), never the
        # variant's own `_block`.
        "block": attr.label(providers = [LedareBlockInfo]),
        "child_forms_stated": attr.bool(),
        "descriptors": attr.label(allow_single_file = [".binpb"]),
        "kind": attr.string(mandatory = True, values = ["parameters", "requirements"]),
        "layoutless": attr.bool(),
        "message": attr.string(),
        "out": attr.output(mandatory = True),
        "pdk": attr.string(),
        "source": attr.string(),
        "src": attr.label(mandatory = True, allow_single_file = [".txtpb", ".binpb"]),
        "sweep": attr.string(),
        # For a block's requirements: its `verification`, whose
        # requirements message and descriptors read them.
        "verification": attr.label(providers = [LedareVerificationInfo]),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
    },
)

def _schematic_circuit_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    pdk_info = info.pdks[pdk]
    bindings = ctx.outputs.bindings or ctx.actions.declare_file(
        ctx.label.name.removesuffix("_schematic_circuit") + "_bindings.binpb",
    )
    files = [ctx.outputs.circuit, ctx.outputs.images, bindings]

    # A schematic file's circuit, from its front end's action and the finish's,
    # from the parameters in binary, programs in Rust that run no Python.
    out = script_circuit_actions(
        ctx,
        info,
        pdk,
        parameters = ctx.file.parameters_binary,
        pdk_descriptor = pdk_info.descriptor,
        front_ends = {
            ".schi": ctx.attr._schi_declarations[DefaultInfo].files_to_run,
            ".schi.star": ctx.attr._script_declarations[DefaultInfo].files_to_run,
        },
        finish = ctx.attr._finish[DefaultInfo].files_to_run,
        circuit = ctx.outputs.circuit,
        images = ctx.outputs.images,
        bindings = bindings,
    )
    groups = {
        "bindings": depset([out.bindings]),
        "declarations": depset([out.declarations]),
    }
    if out.scene:
        groups["scene"] = depset([out.scene])
    if out.symbol:
        groups["symbol"] = depset([out.symbol])
    return [
        DefaultInfo(files = depset(files), data_runfiles = ctx.runfiles(files = files)),
        _SchematicCircuitInfo(
            pdk = pdk,
            bindings = out.bindings,
            circuit = ctx.outputs.circuit,
            declarations = out.declarations,
            scene = out.scene,
            symbol = out.symbol,
        ),
        # For the checks of a target without a layout, in the
        # place of the circuit that its layout would draw.
        LedareCircuitInfo(
            bindings = out.bindings,
            block = info.block,
            circuit = ctx.outputs.circuit,
            declarations = out.declarations,
            pdk = pdk,
            pdk_info = pdk_info,
        ),
        OutputGroupInfo(**groups),
    ]

# A block's or a variant's circuit on a process from its schematic file
# (`name_<pdk>_schematic_circuit.binpb`, a binary Package), the images of
# its nets under its schematic's pairs (`name_<pdk>_net_images.binpb`, a
# binary NetImages), and its span-free schematic instance bindings
# (`name_<pdk>_bindings.binpb`, a binary SchematicBindings), written by its
# front end's and finish's actions (script_circuit_actions in
# ledare/schematic/procedural/script.bzl), whose declarations
# (`name_<pdk>_declarations.binpb`) are its `declarations` output group.
_schematic_circuit = rule(
    implementation = _schematic_circuit_impl,
    attrs = {
        "bindings": attr.output(),
        # The block's or the variant's `name` (`name_library`).
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "circuit": attr.output(mandatory = True),
        "images": attr.output(mandatory = True),
        "parameters_binary": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "pdk": attr.string(mandatory = True),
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
    `scene` on `pdk`); a script or undrawn child gets `--module-reason`, plus
    `--module-declarations` when its declarations exist so its port groups can
    be shown on parent instances.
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
                if view and view.declarations:
                    args.append("--module-declarations=" + view.declarations.path)
                    files.append(view.declarations)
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
        "parameters_message": "Full proto message name of the block's parameters, or empty string if undeclared.",
        "requirements_message": "Full proto message name of the block's requirements, or empty string if the block has no verification.",
        "variant_of": "The base block or variant's `_BlockParametersViewInfo` for a `ledare_variant`, else None.",
    },
)

_ParametersViewBinariesInfo = provider(
    doc = "View-only compiled `.binpb` files gathered for `_parameters_view` across ancestors and children without adding dependencies to `_block`.",
    fields = {
        "nodes": "Dict from canonical `_block` label id (`str(target.label)`) to a struct of per-PDK compiled `.binpb` files, raw source short paths and the dicts of `ledare_values`.",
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
    raw_parameters = {}
    raw_requirements = {}

    for pdk in info.processes:
        merged_p = info.parameters_files.get(pdk)
        if merged_p != None:
            parameters_binary[pdk] = merged_p
        p_dep = ctx.rule.attr.parameters_files.get(pdk)
        if p_dep != None and _BuiltProtoInfo in p_dep and p_dep[_BuiltProtoInfo].origins != None:
            raw_parameters[pdk] = p_dep[_BuiltProtoInfo].origins

        merged_r = info.requirements_files.get(pdk)
        if merged_r != None:
            requirements_binary[pdk] = merged_r
        r_dep = ctx.rule.attr.requirements_files.get(pdk)
        if r_dep != None and _BuiltProtoInfo in r_dep and r_dep[_BuiltProtoInfo].origins != None:
            raw_requirements[pdk] = r_dep[_BuiltProtoInfo].origins

    nodes[pv.id] = struct(
        parameters_binary = parameters_binary,
        requirements_binary = requirements_binary,
        raw_parameters = raw_parameters,
        raw_requirements = raw_requirements,
    )
    return [_ParametersViewBinariesInfo(nodes = nodes)]

# View-only aspect attached exclusively to `_parameters_view.block` that
# collects ancestor (`variant_of`) and child merged `.binpb` files and Stage-1
# compiled raw `.binpb` overlays, or for one that `ledare_values` wrote its
# own file and dict (`_origins`), without adding dependencies to `_block`.
_parameters_view_binaries = aspect(
    implementation = _parameters_view_binaries_impl,
    attr_aspects = ["deps", "children"],
)

_ProtoSourcesInfo = provider(
    doc = "Per-schema protobuf closures gathered for `_parameters_view`, keeping parameter and requirement schemas separate.",
    fields = {
        "param_schemas": "Depset of immutable schema structs from `deps` and `children` (never `verification`).",
        "req_schemas": "Depset of immutable schema structs from `verification`, `spec_data`, `descriptors`, and `deps` (never `children`).",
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
    for attr_name in ("deps", "verification", "spec_data", "descriptors"):
        for dep in _attr_targets(ctx.rule.attr, attr_name):
            if _ProtoSourcesInfo in dep:
                req_schemas.append(dep[_ProtoSourcesInfo].req_schemas)
    return [_ProtoSourcesInfo(
        param_schemas = depset(transitive = param_schemas),
        req_schemas = depset(transitive = req_schemas),
    )]

# View-only aspect collecting per-`proto_library` schema closures (descriptor
# sets, canonical import roots, and `.proto` sources), kept separated between
# parameters (`deps` + `children`) and requirements (`verification`'s
# `spec_data` + `deps`) so
# independent schemas sharing an import path (e.g. a child's spec-only proto)
# never shadow each other, without altering any non-view action's inputs or
# cache keys.
_proto_sources = aspect(
    implementation = _proto_sources_impl,
    attr_aspects = ["deps", "verification", "spec_data", "descriptors", "children"],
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
    if not root.parameters_message:
        fail("%s: %s has no declared parameters_message" % (ctx.label, root.block))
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
                raw_p = ctx.attr.raw_parameters_binary[_BlockProtoBinaryInfo].origins if ctx.attr.raw_parameters_binary else None
                raw_r = ctx.attr.raw_requirements_binary[_BlockProtoBinaryInfo].origins if include_reqs and ctx.attr.raw_requirements_binary else None
            else:
                node_bins = aspect_nodes.get(node.id)
                if node_bins == None:
                    fail("%s: missing compiled binary inputs for %s" % (ctx.label, node.block))
                p_bin = node_bins.parameters_binary.get(pdk)
                r_bin = node_bins.requirements_binary.get(pdk) if include_reqs else None
                raw_p = node_bins.raw_parameters.get(pdk)
                raw_r = node_bins.raw_requirements.get(pdk) if include_reqs else None
            if p_bin == None:
                fail("%s: %s has no binary parameters on %s" % (ctx.label, node.block, pdk))

            # A raw file's values, and those of the dict of the
            # `ledare_values` that wrote it, if one did, apart (`_origins`).
            raw_p_bin = raw_p.file if raw_p else None
            raw_p_short = raw_p.short_path if raw_p else None
            raw_p_vals = raw_p.json if raw_p else None
            raw_r_bin = raw_r.file if raw_r else None
            raw_r_short = raw_r.short_path if raw_r else None
            raw_r_vals = raw_r.json if raw_r else None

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

            # The manifest's fields keep their names
            # (ledare/view/parameters/collect_manifest.proto).
            if node.parameters_message:
                node_fields["parameters_type"] = node.parameters_message
            if r_bin != None:
                node_fields["requirements_binary"] = r_bin.path
            if include_reqs and node.requirements_message:
                node_fields["requirements_type"] = node.requirements_message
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
    pdk_descriptor = info.pdks[pdk].descriptor
    probe_group = "%s@%s" % (root.block, pdk) if pdk else root.block
    hierarchy = _parameters_view_hierarchy(root, info, pdk)
    render_args = [
        "--data=" + data_file.path,
        "--pdk-descriptor=" + pdk_descriptor.path,
        "--probe-group=" + probe_group,
    ]
    render_inputs = [data_file, pdk_descriptor]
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
        fail("%s: %s has no verification, so it has no bench scenes" % (ctx.label, info.block))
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
    pdk_descriptor = info.pdks[pdk].descriptor
    out = ctx.outputs
    block = ctx.label.name.removesuffix(ctx.attr.suffix).removesuffix("_" + pdk)
    checked = _view_checks(ctx)
    args = [
        "--bench=" + data.bench.path,
        "--spec=" + data.spec.path,
        "--bench-name=" + data.bench.short_path,
        "--spec-name=" + data.spec.short_path,
        "--descriptors=" + data.descriptors.path,
        "--parameters-type=" + data.parameters_message,
        "--requirements-type=" + data.requirements_message,
    ] + ["--type=%s=%s" % (found.name, found.description.path) for found in data.types] + [
        "--circuit=" + circ.circuit.path,
        "--parameters=" + ctx.file.parameters_binary.path,
        "--requirements=" + requirements.path,
        "--pdk-descriptor=" + pdk_descriptor.path,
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
        pdk_descriptor,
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
        output_groups["show_requests"] = depset(checked.show_requests)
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
    show_requests = []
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

        # Each stage's index and simulations, of which the view takes each
        # simulation's fixture, condition, analyses and bindings, and each
        # set's results directories, in the simulator's order.
        for index in simulations.compiled:
            args.append("--compiled=%s=%s" % (check, index.path))
            inputs.append(index)
        for stage_simulations in simulations.simulations:
            args.append("--simulations=%s=%s" % (check, stage_simulations.path))
            inputs.append(stage_simulations)
        for name, results in result_directories(simulations.results):
            args.append("--results=%s=%s=%s" % (check, name, results.path))
            inputs.append(results)
        figures = _view_figures(ctx, check, pool)
        show_requests.extend(figures.requests)
        for response in figures.responses:
            args.append("--figures=%s=%s" % (check, response.path))
            inputs.append(response)
    return struct(args = args, inputs = inputs, show_requests = show_requests)

def _view_figures(ctx, check, pool):
    """The figures that the types that show give of a check's calls.

    The view's own actions, which no check runs: figure_requests writes
    each type's show calls from the pool's last plan, its first round's
    calls, its results and its extractions, as the runner's `extract`
    reads them, naming each analysis's plot and each series's vector
    there, holding no value (an empty file of a type that doesn't show);
    and each type's program answers its own through `answered_calls`,
    taking the same results' directories in the same order as declared
    inputs, which the answering tool doesn't start of an empty file
    (decisions/specs.md, "A measurement type shows the figure that it
    judges, ..."). Stale-results removal (`LedareRemoveStaleResults`)
    already precedes both actions through `simulations.manifest` (the
    final round's merged plan) and `runner.extracted`, which
    `LedareFigureRequests` reads and `LedareMeasurementShow` depends on
    through its requests file. A spec without measurement types has no
    figures, so no action is declared and empty lists are returned.

    Returns:
      A struct of `responses`, the Files of the types' responses, and
      `requests`, the Files of their show calls.
    """
    data = ctx.attr.block[LedareBlockInfo].spec_data
    if not data.types:
        return struct(responses = [], requests = [])
    runner = pool[RunnerPoolInfo]
    simulations = pool[SimulationsInfo]
    prefix = "%s_%s_figures/" % (ctx.label.name, check)
    requests = {
        found.name: ctx.actions.declare_file(prefix + found.name + "_requests.binpb")
        for found in data.types
    }
    read = pool_files(simulations)
    descriptor_args = ["--descriptors=" + data.descriptors.path] if data.descriptors else []
    descriptor_inputs = [data.descriptors] if data.descriptors else []
    single_cpu_action(
        ctx,
        runner = ctx.attr._figure_requests[DefaultInfo].files_to_run,
        args = [
            "--plan=" + simulations.manifest.path,
            "--extracted=" + runner.extracted.path,
        ] + descriptor_args + [
            "--first=%s=%s" % (name, file.path)
            for name, file in runner.first.items()
        ] + [
            "--first-inputs=%s=%s" % (name, file.path)
            for name, file in runner.first_inputs.items()
        ] + read.args + [
            "--type=%s=%s" % (found.name, found.description.path)
            for found in data.types
        ] + ["--requests=%s=%s" % (name, file.path) for name, file in requests.items()],
        inputs = [simulations.manifest, runner.extracted] + descriptor_inputs +
                 runner.first.values() + runner.first_inputs.values() + read.files +
                 [found.description for found in data.types],
        outputs = requests.values(),
        mnemonic = "LedareFigureRequests",
        progress_message = "Writing the show calls of %{label}",
    )

    # Each show answering action takes the same results' directories as
    # `LedareFigureRequests`, in the same order, as declared inputs so that
    # the program's in-place plot mapping is sound; stale-results removal
    # precedes it through `requests[found.name]` -> `simulations.manifest`.
    answered = [
        answered_calls(
            ctx,
            found,
            requests[found.name],
            prefix + found.name + "_responses.binpb",
            results = read.results,
            mnemonic = "LedareMeasurementShow",
            progress_message = "Showing %s for %%{label}" % found.name,
        )
        for found in data.types
    ]
    return struct(responses = answered, requests = requests.values())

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

# A block's spec check's results as a page (`name_<pdk>_verification_view`, the
# check after layout beside the one before it, and
# `name_<pdk>_prelayout_verification_view`, the check before layout alone; of a block
# without a layout `name_<pdk>_verification_view` is an alias of its
# `name_<pdk>_prelayout_verification_view`, the same page built once, so that every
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
_verification_view = rule(
    implementation = _bench_view_impl,
    attrs = _VIEW_ATTRS | {
        # The layout's view of a block with a layout, its
        # `name_<pdk>_gds_view`, whose fragment the page after layout holds;
        # none of the page before layout alone, which reads none of the
        # layout, as its check doesn't.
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
    """The attributes of a verification view of `name` on `pdk` beside its checks'.

    Args:
      name: The block's or variant's name.
      block: Its `name` (`name_library`).
      pdk: The process.
      kind: "prelayout_verification_view" or "verification_view", what the
        target's and its files' names end with.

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
        requirements_binary = ":" + prefix + "_requirements_binary",
        scenes = ":" + prefix + "_bench_scenes",
        summary = prefix + "_" + kind + "_summary.txt",
        tags = ["manual"],
        testonly = True,
        visibility = _package_default(),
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

def _parameters_descriptors_impl(ctx):
    sets = depset(transitive = [dep[ProtoSetsInfo].sets for dep in ctx.attr.deps])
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
        # file, its `deps` and children, as its `name` writes its generator
        # file from this set.
        "deps": attr.label_list(mandatory = True, aspects = [proto_sets]),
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

# A label of Ledare's own repository, whose name a label's is compared with.
_LEDARE = Label("//ledare:internal")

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

def _swept_base(target, base):
    """Fails if a variant's block is a variant that a sweep made.

    No variant is a variant of a sweep's, of any sweep, as `ledare_sweep`
    makes each of its variants of the block itself. Every rule that reads
    a variant's block calls this first: `_block`, of the variant's `name`,
    and `_variant_block`, which the rules of its parameters and requirements
    call, so that no target of the variant, built directly, reaches a
    sweep's variant around the check (decisions/blocks.md, "A sweep's
    targets are `testonly`, ...").

    Args:
      target: What the error names, the variant or its target.
      base: The LedareBlockInfo of the variant's block.
    """
    if base.sweep:
        fail("%s: its block, %s, is a variant that the sweep %s made, which no variant can be a variant of: a sweep's variant is for exploring, and one to keep is a ledare_variant of the block that the sweep sweeps, at its parameters" % (target, base.block, base.sweep))

def _swept_children(target, children, sweep = ""):
    """Fails if a child is a variant that another sweep made.

    A sweep's variant is a child only of a variant of the same sweep, as
    `ledare_sweep` makes a parent's variant that places a child's variant,
    compared by the sweep's whole label, its repository's name included.
    Every rule that takes `children` calls this first.

    Args:
      target: What the error names, the parent.
      children: Dict from a field to the child's target.
      sweep: The parent's own sweep's label, or "" for a block or a variant
        that no sweep made.
    """
    for field, child in children.items():
        found = child[LedareBlockInfo]
        if found.sweep and found.sweep != sweep:
            fail("%s: its child `%s`, %s, is a variant that the sweep %s made, which only that sweep's own variants can place" % (target, field, found.block, found.sweep))

def _variant_verification(ctx, base):
    """What a variant's own verification gives its checks.

    In place of its block's (`ledare_variant`'s `verification`): a verification of the block's parameters message, whose requirements
    message is the block's, as the variant's requirements merge over its
    block's: its spec of data, its hooks, its libraries and the module of
    its gradients, as a block's `name` takes them of its own.

    Args:
      ctx: The variant's `name`'s context, whose `verification` it reads.
      base: The LedareBlockInfo of the variant's block.

    Returns:
      A struct of LedareBlockInfo's fields of a spec: `process`, `spec`,
      `spec_data`, `spec_file` and `spec_libraries`.
    """
    verification = ctx.attr.verification[LedareVerificationInfo]
    if verification.parameters_message != base.script.parameters_message:
        fail("%s: its verification, %s, states the parameters message %s, but its block's, %s's, is %s: a verification states the message of the block that it verifies" % (
            ctx.attr.block,
            verification.label,
            verification.parameters_message,
            base.block,
            base.script.parameters_message,
        ))
    requirements = base.spec_data.requirements_message if base.spec_data else None
    if verification.requirements_message != requirements:
        fail("%s: its verification, %s, states the requirements message %s, but its block's, %s's, is %s, whose requirements the variant's merge over" % (
            ctx.attr.block,
            verification.label,
            verification.requirements_message,
            base.block,
            requirements,
        ))
    return struct(
        process = verification.process,
        # A spec of data's class is named by its hooks' file, as a block's.
        spec = _DATA_SPEC_MODULE + ":" + _rlocationpath(ctx, verification.hooks),
        spec_data = verification.data,
        spec_file = verification.hooks,
        spec_libraries = verification.spec_libraries,
    )

def _inherited_estimates(ctx, base):
    """What a variant takes of Ledare's estimates when it inherits its block's.

    Of `ledare_variant`'s `inherit_estimates`: its block's extraction's files of them on each of the variant's
    processes, of each kind and with their reasons, and of its own figures
    for its devices' transients, in place of the variant's own, from the
    block's LedareBlockInfo, as no macro can read them when BUILD files load;
    and over them, on its process, a sweep's own declines and overrides
    (`estimates`, `_sweep_estimates`), of a sweep's variant.

    Args:
      ctx: The variant's `name`'s context.
      base: The LedareBlockInfo of the variant's block, or None of a block.

    Returns:
      A tuple of LedareBlockInfo's `estimates`, `estimate_reasons`,
      `transient_figures_files`, `effective_inputs`, and
      `inheritable_effective_inputs`.
    """
    if not base:
        fail("%s: a block's `name` inherits no estimates, which only a variant takes from its block (`inherit_estimates`)" % ctx.label)
    processes = ctx.attr.processes
    estimates = {pdk: base.estimates[pdk] for pdk in processes if pdk in base.estimates}
    reasons = {pdk: base.estimate_reasons[pdk] for pdk in processes if pdk in base.estimate_reasons}
    figures = {pdk: base.transient_figures_files[pdk] for pdk in processes if pdk in base.transient_figures_files}
    effective = {pdk: base.inheritable_effective_inputs[pdk] for pdk in processes if pdk in base.inheritable_effective_inputs}
    inheritable = dict(effective)
    swept = getattr(ctx.attr, "estimates", None)
    if swept:
        found = swept[_SweptEstimatesInfo]
        estimates[found.pdk] = found.estimates
        reasons[found.pdk] = found.estimate_reasons
        effective[found.pdk] = found.effective_inputs
        inheritable[found.pdk] = found.effective_inputs
    return estimates, reasons, figures, effective, inheritable

def _stated_stages(ctx, base, sweep):
    """Fails unless a variant states its block's number of stages.

    A variant states its block's schedule's number of stages where it isn't
    Ledare's default, `simulation_stages`, as its
    pools' rounds are declared by it (`_pool_targets` in
    ledare/spec/simulation.bzl), when BUILD files load, where its block's
    can't be read. A variant of a variant states its block's, which is its
    block's block's. A sweep's states it by the sweep's argument, which the
    error names with the sweep.

    Args:
      ctx: The variant's `_block`'s context, with `stages`, the number that
        it states, 0 where it states none, and of a sweep's variant
        `stages_argument`.
      base: Its block's LedareBlockInfo.
      sweep: The sweep that made it, or "".
    """
    stated = ctx.attr.stages or DEFAULT_STAGES
    expected = base.simulations.stages
    if stated == expected:
        return
    argument = getattr(ctx.attr, "stages_argument", "") or "`simulation_stages = %d`"
    said = (
        "states %s" % (argument % ctx.attr.stages) if ctx.attr.stages else "states no schedule, so its pools have Ledare's default, %d stage," % DEFAULT_STAGES
    )
    where = "on the sweep %s" % sweep if sweep else "as no variant's BUILD file can read its block's"
    fail("%s %s but its block, %s, has %d stages: state %s, %s" % (
        ctx.attr.block,
        said,
        base.block,
        expected,
        argument % expected,
        where,
    ))

def _check_facts_pdks(target_name, facts_label, facts_pdks, base):
    """Refuse facts whose PDK labels disagree with a base block's `LedareBlockInfo.pdks`.

    Variants and sweeps resolve PDKs early through `<base>_facts` so shared
    `ledare_exceptions` targets stay acyclic. If `<base>` is a hand-written
    alias whose `<alias>_facts` points to another block's facts, its early
    `PdkInfo` map can differ from the actual base block's; hold them to the
    same `ledare_pdk` target per process here, where `LedareBlockInfo` is
    available.
    """
    for pdk, pdk_info in sorted(facts_pdks.items()):
        base_pdk = base.pdks.get(pdk)
        if base_pdk == None:
            fail("%s: facts (%s) map %s to %s, but base block %s has no PDK %s (only %s)" % (
                target_name,
                facts_label,
                pdk,
                pdk_info.label,
                base.block,
                pdk,
                ", ".join(base.processes),
            ))
        if base_pdk.label != pdk_info.label:
            fail("%s: facts (%s) map %s to %s, but base block %s maps %s to %s: a variant's or sweep's `<base>_facts` must match its base block's PDKs" % (
                target_name,
                facts_label,
                pdk,
                pdk_info.label,
                base.block,
                pdk,
                base_pdk.label,
            ))

def _block_impl(ctx):
    if len(ctx.attr.deps) != 1:
        fail("%s forwards one library, not %d" % (ctx.label, len(ctx.attr.deps)))
    code = ctx.attr.deps[0]

    # The sweep that made the variant (`_sweep_block`), or "" for every
    # other block and variant (`_block`, which has no `sweep`).
    sweep = getattr(ctx.attr, "sweep", "")

    # A variant's `deps` is its block's target, which it forwards as a
    # block forwards its code, and whose LedareBlockInfo gives what the
    # variant shares with the block: its code's entry points and binaries,
    # and its children. Its built files and loading-time facts are its own.
    base = code[LedareBlockInfo] if LedareBlockInfo in code else None

    # A sweep's variant is placed only by its own sweep's variants: as no
    # variant's block and as no other's child, which another sweep's
    # variant, `testonly` as it is, could otherwise be; every target that
    # isn't `testonly`, a block's code and its verification among them,
    # Bazel refuses it (decisions/blocks.md, "A sweep's targets are
    # `testonly`, ...").
    if base:
        _swept_base(ctx.attr.block, base)
        if getattr(base, "carries_forms", False):
            if sweep:
                fail("%s: %s carries child_forms (%s), and ledare_sweep of a target that carries child_forms isn't supported yet" % (
                    sweep,
                    base.block,
                    format_child_forms(base.child_forms),
                ))
            if not ctx.attr.child_forms_stated:
                fail("%s: its block %s carries child_forms (%s), which a variant doesn't inherit: state `child_forms` explicitly (each field again, or `child_forms = {}` for none)" % (
                    ctx.attr.block,
                    base.block,
                    format_child_forms(base.child_forms),
                ))
    _swept_children(ctx.attr.block, ctx.attr.children, sweep)
    exceptions_info = ctx.attr.exceptions[_ExceptionsInfo]
    if ctx.attr.facts:
        pdks = ctx.attr.facts[_FactsInfo].pdks
        facts_validation = depset(transitive = [pdk_info.validation for pdk_info in pdks.values()])
        if base:
            _check_facts_pdks(ctx.attr.block, ctx.attr.facts.label, pdks, base)
    elif base:
        pdks = {pdk: base.pdks[pdk] for pdk in ctx.attr.processes if pdk in base.pdks}
        facts_validation = depset(transitive = [pdk_info.validation for pdk_info in pdks.values()])
    else:
        pdks = exceptions_info.pdks
        facts_validation = depset()
    if base:
        _check_facts_pdks(
            ctx.attr.block,
            ctx.attr.exceptions.label,
            {pdk: exceptions_info.pdks[pdk] for pdk in ctx.attr.processes if pdk in exceptions_info.pdks},
            base,
        )

    # The block's code, forwarded unchanged (`_forwarded`), with this
    # target's exceptions and PDK validations merged into `_validation` so
    # building the block or any dependent validates its exceptions file and
    # PDK names without making exception outputs inputs to layout or
    # measurement actions. A rule that reads LedareBlockInfo reads these from
    # the same target. No default files: `$(locations ...)` of a block names
    # none of its sources, which are private to its package.
    providers = _forwarded(code, validation = depset(transitive = [exceptions_info.validation, facts_validation]))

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
    if (ctx.attr.layout_edit or (base and not ctx.attr.layoutless and base.layout_edit)) and not ctx.attr.block.startswith(LEDARE_FIXTURES):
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
        # A variant's own children in place of some of its block's
        # (`ledare_variant`'s `children`), each its block's child at other
        # parameters, and its own verification in place of its block's
        # (`verification`): what it shares with its block but those.
        children = _child_variants(
            ctx.attr.block,
            base,
            ctx.attr.children,
            sweep,
            ctx.attr.layoutless or not base.layout,
            ctx.attr.children_cells,
            ctx.attr.children_circuits,
            child_forms = ctx.attr.child_forms,
            processes = ctx.attr.processes,
        ) if ctx.attr.children else base.children
        spec = _variant_verification(ctx, base) if ctx.attr.verification else base

        # Its layout is its block's, or none where it states that it has
        # none (`layoutless`), whatever its block has.
        drawn = None if ctx.attr.layoutless else base
        shared = struct(
            children = children,
            diagram = drawn.diagram if drawn else None,
            generator = base.generator,
            generator_identity = base.generator_identity,
            layout = drawn.layout if drawn else None,
            layout_edit = drawn.layout_edit if drawn else None,
            layout_script = drawn.layout_script if drawn else None,
            process = spec.process,
            script = base.script,
            spec = spec.spec,
            spec_data = spec.spec_data,
            spec_file = spec.spec_file,
            spec_libraries = spec.spec_libraries,
            spec_pdks = tuple(sorted(pdks)) if ctx.attr.verification else base.spec_pdks,
        )
        view_children = code[_BlockViewChildrenInfo].children if _BlockViewChildrenInfo in code else {}
        if ctx.attr.children and view_children:
            # Its own children's view inputs in place of its block's.
            views_by_block = {found.block: found for found in [target[_BlockSchematicViewsInfo] for target in ctx.attr.children_views]}
            view_children = dict(view_children)
            for field, target in ctx.attr.children.items():
                found = views_by_block.get(target[LedareBlockInfo].block)
                if field in view_children and found:
                    view_children[field] = found
    else:
        for attribute in ("parameters_message", "script", "script_descriptors", "stages"):
            if not getattr(ctx.attr, attribute):
                fail("%s: a block's `name` states its %s, which only a variant's takes from its block" % (ctx.label, attribute))
        if ctx.attr.layoutless:
            fail("%s: a block's `name` has a layout where it names one, `diagram` or `layout_script`, so only a variant's states that it has none (`layoutless`)" % ctx.label)

        # Its generator file, which the framework's programs, the drawers
        # and its description read, as a block that isn't finished has one
        # too: written here, which has the schematic file, the descriptor
        # set and the children already (docs/proposals/done/
        # symbolic_block_macros.md, "The block's description").
        generator = ctx.actions.declare_file(ctx.label.name + "_generator.binpb")
        generator_file_action(
            ctx,
            out = generator,
            script = ctx.file.script,
            descriptors = ctx.file.script_descriptors,
            parameters_message = ctx.attr.parameters_message,
            children = {field: target[LedareBlockInfo].generator for field, target in ctx.attr.children.items()},
            front_end = ctx.executable._schi_declarations if schematic_kind(ctx.file.script.basename) == ".schi" else ctx.executable._script_declarations,
            finish = ctx.executable._finish,
            writer = ctx.executable._generator_writer,
        )
        identity = ctx.actions.declare_file(ctx.label.name + "_generator_identity.binpb")
        generator_identity_action(ctx, out = identity, generator = generator, writer = ctx.executable._generator_writer)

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
            parameters_message = ctx.attr.parameters_message,
        )

        # Its verification, which can't depend on the block, so states the
        # parameters message itself, which must be the block's own.
        verification = ctx.attr.verification[LedareVerificationInfo] if ctx.attr.verification else None
        if verification and verification.parameters_message != ctx.attr.parameters_message:
            fail("%s: its verification, %s, states the parameters message %s, but the block's is %s: a verification states the message of the block that it verifies" % (
                ctx.attr.block,
                verification.label,
                verification.parameters_message,
                ctx.attr.parameters_message,
            ))
        data = verification.data if verification else None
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
            generator_identity = identity,
            layout = (diagram or layout_script).file.short_path if diagram or layout_script else None,
            layout_edit = ctx.attr.layout_edit[LedareLayoutEditInfo].program if ctx.attr.layout_edit else None,
            layout_script = layout_script,
            process = verification.process if verification else None,
            script = script,
            # A spec of data's class is named by its hooks' file, as a
            # program imports it (ledare/spec/data_spec.py) from its
            # runfiles.
            spec = _DATA_SPEC_MODULE + ":" + _rlocationpath(ctx, verification.hooks) if verification else None,
            spec_data = data,
            spec_file = verification.hooks if verification else None,
            spec_libraries = verification.spec_libraries if verification else None,
            spec_pdks = tuple(sorted(pdks)) if verification else (),
        )

    # A variant's schedule is its block's, whose number of stages the
    # variant states where it isn't Ledare's default, since its pools'
    # rounds are declared by it when BUILD files load, where the block's
    # can't be read; here it is held to the block's (decisions/netlists_and_simulation.md, "A pool's stages are
    # declared by the number that its block or its variant states, ...").
    if base:
        _stated_stages(ctx, base, sweep)
        simulations = base.simulations
    else:
        simulations = simulation_schedule(stages = ctx.attr.stages)
    symmetry_simulations = simulation_schedule(stages = SYMMETRY_STAGES)

    # What it takes of Ledare's estimates, and its own figures for its
    # devices' transients: its own extraction's, or a variant's block's,
    # which it inherits (`inherit_estimates`), with a sweep's own over them
    # (`_sweep_estimates`).
    estimates = exceptions_info.estimates
    estimate_reasons = exceptions_info.estimate_reasons
    transient_figures = exceptions_info.transient_figures
    effective_inputs = exceptions_info.effective_inputs
    inheritable_effective_inputs = exceptions_info.inheritable_effective_inputs
    if ctx.attr.inherit_estimates:
        (
            estimates,
            estimate_reasons,
            transient_figures,
            effective_inputs,
            inheritable_effective_inputs,
        ) = _inherited_estimates(ctx, base)

    # A parent and every child it places on a process must resolve that
    # process to the same `ledare_pdk` target, so a parent cannot place a
    # child drawn on a different PDK under the same short name.
    for field, child in shared.children.items():
        for pdk, pdk_info in pdks.items():
            child_pdk = child.info.pdks.get(pdk)
            if child_pdk and child_pdk.label != pdk_info.label:
                fail("%s: child `%s` (%s) maps %s to %s, not %s: a parent and its children must use the same ledare_pdk target for a process" % (
                    ctx.attr.block,
                    field,
                    child.info.block,
                    pdk,
                    child_pdk.label,
                    pdk_info.label,
                ))

    # Check `child_forms` and effective children carrying forms
    # (proposals/done/child_forms.md): only a layoutless variant may carry forms,
    # every stated field must exist and be valid, `"schematic"` is allowed only
    # on a child that carries forms (and refused on plain children), `"extracted"`
    # requires layout+spec on every process, and any effective child carrying
    # forms must be stated as `"schematic"` by a layoutless variant.
    child_forms = dict(ctx.attr.child_forms)
    _check_child_forms(
        ctx.attr.block,
        base.block if base else ctx.attr.block,
        ctx.attr.layoutless,
        ctx.attr.processes,
        shared.children,
        child_forms,
        is_variant = bool(base),
    )

    # Its `block` holds no repository, which this target's label does.
    target_label = Label("@@%s%s" % (ctx.label.repo_name, ctx.attr.block))

    if (ctx.attr.interface_declarations or (base and not ctx.attr.layoutless and base.interface_declarations)) and not _of_ledare_tests(ctx.label):
        fail("%s: `interface_declarations` is for Ledare's fixtures alone, under %s: author interfaces in the block's layout file instead" % (ctx.attr.block, LEDARE_FIXTURES))
    if ctx.attr.interface_declarations and (ctx.attr.layoutless or not shared.layout):
        fail("%s: interface_declarations requires a layout" % ctx.attr.block)
    if base and not ctx.attr.layoutless:
        interface_declarations = {
            pdk: f
            for pdk, f in base.interface_declarations.items()
            if pdk in ctx.attr.processes
        }
    else:
        interface_declarations = {}
    for pdk, target in ctx.attr.interface_declarations.items():
        if pdk not in ctx.attr.processes:
            fail("%s: interface_declarations lists process %r not in %r" % (ctx.attr.block, pdk, ctx.attr.processes))
        interface_declarations[pdk] = _single_file(target)

    # Nothing here reaches the runfiles of what depends on the block: a
    # check that needs a file gets it from this provider, as the matching
    # test gets the parameter files of the blocks that it knows as drawn by
    # their own tests (_matching_arguments).
    providers.append(LedareBlockInfo(
        block = ctx.attr.block,
        carries_forms = bool(child_forms),
        child_forms = child_forms,
        children = shared.children,
        diagram = shared.diagram,
        effective_inputs = effective_inputs,
        electromigration_opt_out = exceptions_info.electromigration_opt_out,
        estimates = estimates,
        estimate_reasons = estimate_reasons,
        exceptions = exceptions_info.checks,
        guideline_files = exceptions_info.guidelines,
        inheritable_effective_inputs = inheritable_effective_inputs,
        interface_declarations = interface_declarations,
        label = target_label,
        owner = base.owner if base else target_label,
        generator = shared.generator,
        generator_identity = shared.generator_identity,
        layout = shared.layout,
        layout_edit = shared.layout_edit,
        layout_script = shared.layout_script,
        parameters_files = {pdk: _single_file(target) for pdk, target in ctx.attr.parameters_files.items()},
        pdks = pdks,
        pex = ctx.attr.pex,
        process = shared.process,
        processes = ctx.attr.processes,
        requirements_files = {pdk: _single_file(target) for pdk, target in ctx.attr.requirements_files.items()},
        script = shared.script,
        simulations = simulations,
        spec = shared.spec,
        spec_data = shared.spec_data,
        spec_file = shared.spec_file,
        spec_libraries = shared.spec_libraries,
        spec_pdks = shared.spec_pdks,
        sweep = sweep,
        symmetry_simulations = symmetry_simulations,
        unsimulated = dict(ctx.attr.unsimulated),
        transient_figures_files = transient_figures,
    ))
    providers.append(_BlockViewChildrenInfo(children = view_children))
    params_view_variant_of = code[_BlockParametersViewInfo] if base and _BlockParametersViewInfo in code else None
    own_view_children = {
        field: target[_BlockParametersViewInfo]
        for field, target in ctx.attr.children.items()
        if _BlockParametersViewInfo in target
    }

    # A variant's view's children are its block's, its own in their places.
    params_view_children = dict(params_view_variant_of.children, **own_view_children) if params_view_variant_of else own_view_children
    providers.append(_BlockParametersViewInfo(
        id = str(ctx.label),
        block = ctx.attr.block,
        name = ctx.attr.block.rpartition(":")[2] or ctx.attr.block,
        variant_of = params_view_variant_of,
        children = params_view_children,
        parameters_message = shared.script.parameters_message,
        requirements_message = params_view_variant_of.requirements_message if params_view_variant_of else (shared.spec_data.requirements_message if shared.spec_data else ""),
    ))
    return providers

_SweptEstimatesInfo = provider(
    doc = """What a sweep's variants take of Ledare's estimates on its
process: its block's, which they inherit, with the sweep's own declines and
overrides over them (`_sweep_estimates`), as LedareBlockInfo's `estimates`,
`estimate_reasons`, and `effective_inputs` have them on a process.""",
    fields = {
        "effective_inputs": "The merged reason-free EffectiveInputs File (with empty `unchecked`).",
        "estimate_reasons": "Dict from a reader (`signoff`, `spec`, `table`) to its EstimateReasons File.",
        "estimates": "Dict from a kind of `ESTIMATE_KINDS` to its TakenEstimates File.",
        "own": "The TakenEstimates File of the sweep's own declines and overrides of every kind, which its record names.",
        "pdk": "The sweep's process.",
    },
)

def _sweep_estimates_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    if getattr(info, "carries_forms", False):
        fail("%s: %s carries child_forms (%s), and ledare_sweep of a target that carries child_forms isn't supported yet" % (
            ctx.attr.sweep,
            info.block,
            format_child_forms(info.child_forms),
        ))
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    own = ctx.attr.extract[_ExceptionsInfo]
    if pdk not in own.pdks:
        fail("%s: extract (%s) has no PDK %s (only %s)" % (
            ctx.attr.sweep,
            ctx.attr.extract.label,
            pdk,
            ", ".join(sorted(own.pdks)),
        ))
    _check_facts_pdks(ctx.attr.sweep, ctx.attr.extract.label, {pdk: own.pdks[pdk]}, info)
    args = ctx.actions.args()
    args.add("--sweep=" + ctx.attr.sweep)
    args.add("--pdk=" + pdk)
    args.add("--exceptions=" + ctx.file.exceptions.path)
    mine = ctx.actions.declare_file("%s/%s/sweep_estimates.binpb" % (ctx.label.name, pdk))
    args.add("--own=" + mine.path)
    inputs = [ctx.file.exceptions]
    estimates = {}
    for kind in ESTIMATE_KINDS:
        out = ctx.actions.declare_file("%s/%s/%s_estimates.binpb" % (ctx.label.name, pdk, kind))
        block = info.estimates[pdk][kind]
        swept = own.estimates[pdk][kind]
        args.add("--estimates=%s|%s|%s|%s" % (kind, block.path, swept.path, out.path))
        inputs += [block, swept]
        estimates[kind] = out

    # A block without an exceptions file has no files of reasons, as it
    # takes nothing with a reason.
    reasons = {}
    for reader in _ESTIMATE_REASON_READERS:
        out = ctx.actions.declare_file("%s/%s/estimates_%s.binpb" % (ctx.label.name, pdk, reader))
        block = info.estimate_reasons.get(pdk, {}).get(reader)
        swept = own.estimate_reasons[pdk][reader]
        args.add("--reasons=%s|%s|%s|%s" % (reader, block.path if block else "", swept.path, out.path))
        inputs += [swept] + ([block] if block else [])
        reasons[reader] = out
    effective_out = ctx.actions.declare_file("%s/%s/effective_inputs.binpb" % (ctx.label.name, pdk))
    block_effective = info.inheritable_effective_inputs[pdk]
    swept_effective = own.inheritable_effective_inputs[pdk]
    args.add("--effective-inputs=%s|%s|%s" % (block_effective.path, swept_effective.path, effective_out.path))
    inputs += [block_effective, swept_effective]
    all_outputs = estimates.values() + reasons.values() + [mine, effective_out]
    single_cpu_action(
        ctx,
        runner = ctx.attr._merge[DefaultInfo].files_to_run,
        args = [args],
        inputs = inputs,
        outputs = all_outputs,
        mnemonic = "LedareSweepEstimates",
        progress_message = "Taking the estimates of %{label}",
    )
    return [
        DefaultInfo(files = depset(all_outputs)),
        _SweptEstimatesInfo(
            pdk = pdk,
            estimates = estimates,
            estimate_reasons = reasons,
            own = mine,
            effective_inputs = effective_out,
        ),
    ]

# A sweep's own declines and overrides of Ledare's estimates, over its
# block's, which its variants inherit (`ledare_sweep`'s `exceptions`,
# `<name>_estimates`): the block's extraction's files of each kind and with
# their reasons on the sweep's process, each estimate that the sweep's file
# declines or overrides in its place, its reason naming the sweep
# (ledare/exceptions/sweep_estimates.rs). Its file states those alone, as a
# sweep's variant has no shortfalls of its own to list.
_sweep_estimates = rule(
    implementation = _sweep_estimates_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The sweep's exceptions file, which the action reads to refuse an
        # entry that isn't an estimate's.
        "exceptions": attr.label(mandatory = True, allow_single_file = [".txtpb"]),
        # The sweep's extraction of its file, `<name>_exceptions_extract`.
        "extract": attr.label(mandatory = True, providers = [_ExceptionsInfo]),
        "pdk": attr.string(mandatory = True),
        "sweep": attr.string(mandatory = True),
        "_merge": attr.label(
            default = Label("//ledare/exceptions:sweep_estimates"),
            executable = True,
            cfg = "exec",
        ),
    },
)

# The attributes of a block's `name`, `_block`'s, and of a sweep's
# variant's, `_sweep_block`'s, which has `sweep` too.
_BLOCK_ATTRS = dict(GENERATOR_FILE_ATTRS, **{
    "block": attr.string(mandatory = True),
    # Dict from child field to stated form (`ledare_variant`'s `child_forms`,
    # only with `layoutless = True`); empty for targets carrying no forms.
    "child_forms": attr.string_dict(),
    # Whether `ledare_variant` explicitly stated `child_forms` (including `{}`).
    "child_forms_stated": attr.bool(),
    # Dict from a field of the block's parameters to its child's
    # target, a block's `name`, for a parent; a variant's, the children
    # that it puts in place of its block's there, each a block's or a
    # variant's `name` (`ledare_variant`'s `children`), its block's others
    # its own.
    "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
    # The children's `name_cells`, for a parent with a layout, which
    # places the cells that they gather (_BlockCellsInfo); a variant's, of
    # its own children, as `children`.
    "children_cells": attr.label_list(providers = [_BlockCellsInfo]),
    # The children's `name_schematic_circuits`, for a parent whose
    # schematic is a file, which reads the circuits that they gather
    # (_BlockCircuitsInfo); a variant's, of its own children, as
    # `children`.
    "children_circuits": attr.label_list(providers = [_BlockCircuitsInfo]),
    # The children's `name_schematic_views`, for a parent whose schematic
    # is a drawn `.schi` file, carried on `_BlockViewChildrenInfo` so only
    # `_schematic_view` and `_block_schematic_views` read them; a
    # variant's, of its own children, as `children`.
    "children_views": attr.label_list(providers = [_BlockSchematicViewsInfo]),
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
    # The target's `name_exceptions_extract`, which every block and
    # variant has, of the exceptions that it names or of none (a
    # block's or a variant's own, never its block's).
    "exceptions": attr.label(mandatory = True, providers = [_ExceptionsInfo]),
    # The target's `name_facts`, supplying its `PdkInfo` map.
    "facts": attr.label(providers = [_FactsInfo]),
    # Of a variant, whether it takes what its block takes of Ledare's
    # estimates, and its block's figures for its devices' transients, in
    # place of its own extraction's (`ledare_variant`'s
    # `inherit_estimates`).
    "inherit_estimates": attr.bool(),
    "interface_declarations": attr.string_keyed_label_dict(allow_files = [".binpb"]),
    # A fixture's own program that edits what its layout actions drew
    # (`ledare_block`'s `layout_edit`), made by `ledare_layout_edit`,
    # which a variant takes from its block.
    "layout_edit": attr.label(providers = [LedareLayoutEditInfo]),
    # The block's procedural layout, `layout` of `ledare_block` where it
    # names a `.stk.star` file, from which the framework's actions draw its
    # layout, by the descriptor set of `diagram_descriptors`, as a
    # diagram's; a variant takes it from its block.
    "layout_script": attr.label(allow_single_file = [".stk.star"]),
    # Of a variant, whether it has no layout (`ledare_variant`'s
    # `layout = False`), of a block with one or without: then none of its
    # block's layout, its stick diagram, procedural layout or edit, is in
    # its LedareBlockInfo, which says that it has no layout to what reads
    # it, a parent's checks, its own checks and its sign-off table among
    # them.
    "layoutless": attr.bool(),
    "parameters_files": attr.string_keyed_label_dict(allow_files = [".binpb"], mandatory = True),
    # For a block whose schematic is a file, `ledare_block`'s
    # `parameters_message`; a variant takes it from its block.
    "parameters_message": attr.string(),
    # How much of its extracted wiring its simulations have (`pex_of`).
    "pex": attr.string(default = "full"),
    "processes": attr.string_list(mandatory = True),
    # Without a spec, none: a block may lack one, and then has no
    # requirements.
    "requirements_files": attr.string_keyed_label_dict(allow_files = [".binpb"]),
    # The block's schematic file, a script or a drawn schematic,
    # `schematic` of `ledare_block`, and the descriptor set of its protos,
    # which its parameters are read by (`name_parameters_descriptors`); a
    # variant takes both from its block.
    "script": attr.label(allow_single_file = list(SCHEMATIC_KINDS)),
    "script_descriptors": attr.label(allow_single_file = [".binpb"]),
    # The number of the schedule's stages: a block's own; a variant's, its
    # block's, which it states, or 0 for none, where its block's is
    # Ledare's default (`_stated_stages`).
    "stages": attr.int(),
    # The levels of the stick diagram's or the procedural layout's
    # subcells, `subcell_depth` of `ledare_block`, which a variant takes
    # from its block, as its layout.
    "subcell_depth": attr.int(default = 1),
    # Dict from a kind of simulation that the spec checks leave out to
    # why (`unsimulated`; a block's or a variant's own, never its
    # block's).
    "unsimulated": attr.string_dict(),
    # The block's verification, `ledare_block`'s `verification`: its
    # spec of data, its hooks, the gradients' module that its checks are
    # given and the libraries that read it (LedareVerificationInfo),
    # which a variant takes from its block unless it names its own
    # (`ledare_variant`'s `verification`).
    "verification": attr.label(providers = [LedareVerificationInfo]),
    # The drawing program, which a tool that draws a diagram's or a
    # script's block in its process runs (LedareBlockInfo's `diagram`
    # and `layout_script`), as the build's drawing actions do: the
    # `exec_program` wrapper stands in the tools' target configuration while
    # its backing Rust binary builds in `cfg = "exec"`, as Stick's programs
    # and the schematic front ends do.
    "_draw": attr.label(default = "//ledare/layout/draw:draw", executable = True, cfg = "target"),
    # Stick's programs (`exec_program` wrappers in the tools' target
    # configuration whose backing binaries build in `cfg = "exec"`) and
    # pdk.proto's descriptor set, which a tool that draws a diagram block in
    # its process runs and reads (LedareBlockInfo's `diagram`).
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
})

# A block's `name` (or `name_library`, for an unfinished block or one
# without a spec): its
# code, which it forwards, and LedareBlockInfo, which `ledare_block` fills
# in; or a variant's, which forwards its block's target and takes what it
# shares with the block from the block's LedareBlockInfo
# (`ledare_variant`). See LedareBlockInfo in block_info.bzl for each value.
_block = rule(
    implementation = _block_impl,
    attrs = _BLOCK_ATTRS,
)

# A sweep's variant's `name` (`_sweep_variant`): `_block` with the label of
# the `ledare_sweep` that made it, `sweep`, which its LedareBlockInfo
# carries. A rule of its own, so that `_block`, which `rules_for_tests`
# gives Ledare's tests, takes no `sweep`, and only ledare.bzl's own code
# makes a variant a sweep's (decisions/blocks.md, "A sweep's targets are
# `testonly`, ...").
_sweep_block = rule(
    implementation = _block_impl,
    attrs = dict(_BLOCK_ATTRS, **{
        # The sweep's own declines and overrides of Ledare's estimates over
        # its block's, which the variant inherits (`_sweep_estimates`), or
        # none.
        "estimates": attr.label(providers = [_SweptEstimatesInfo]),
        # How the sweep states the number of the block's stages, with `%d`
        # for it, which the error of a wrong count names (`_stated_stages`).
        "stages_argument": attr.string(),
        # The label of the `ledare_sweep` that made the variant, as `str`
        # of a Label gives it, its repository's name included.
        "sweep": attr.string(mandatory = True),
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

    A label that the macro derives, which Bazel checks from //ledare's
    package: visible where the block's macro made it, and a hand-written
    alias of it grants it to //ledare (docs/writing_a_block.md).

    Args:
      label: The Label of the block's or variant's `name`.

    Returns:
      Its `name_schematic`'s Label.
    """
    return label.same_package_label(label.name + "_schematic")

def _measurement_types_of(label):
    """The label of a block's or variant's `name_measurement_types`.

    Args:
      label: The Label of the block's or variant's `name`, as
        `_schematic_of` takes it.

    Returns:
      Its `name_measurement_types`'s Label.
    """
    return label.same_package_label(label.name + "_measurement_types")

def _verification_measurement_types_impl(ctx):
    return _forwarded(ctx.attr.verification[LedareVerificationInfo].measurement_types)

# A block's `name_measurement_types`: its verification's
# (`ledare_verification`'s `name_measurement_types`), forwarded, which its
# sweep runs in its process, and a variant names by a label that it derives
# from its block's.
_verification_measurement_types = rule(
    implementation = _verification_measurement_types_impl,
    attrs = {
        "verification": attr.label(mandatory = True, providers = [LedareVerificationInfo]),
    },
)

def _block_requirements_impl(ctx):
    pdk = ctx.attr.pdk
    out = ctx.outputs.out or ctx.actions.declare_file(ctx.label.name + ".binpb")
    if ctx.attr.block:
        if ctx.attr.verification:
            fail("%s: a variant's requirements take their verification from its block's LedareBlockInfo" % ctx.label)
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
        if not ctx.attr.verification:
            fail("%s needs `verification` (or `block` for a variant)" % ctx.label)
        data = ctx.attr.verification[LedareVerificationInfo].data
        variant = []
        inputs = [data.descriptors]

    raw_file, raw_short, origins = _stage1_input(ctx, data.requirements_message, [data.descriptors])
    arguments = [
        "--kind=requirements",
        "--descriptor-set=" + data.descriptors.path,
        "--message=" + data.requirements_message,
        "--source=" + ctx.attr.source,
        "--out-binpb=" + out.path,
    ] + variant
    if raw_file:
        arguments += [
            "--file-binpb=" + raw_file.path,
            "--file-path=" + raw_short,
        ]
        inputs.append(raw_file)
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
        _BuiltProtoInfo(raw_file = raw_file, raw_short_path = raw_short, origins = origins),
    ]

# A block's or variant's requirements on a process, `<name>.binpb`:
# deterministic binary proto built and checked by
# `//ledare/params:merge_parameters --kind=requirements` from its optional
# Stage-1 compiled raw file (`file_binary` or `file`), which may be one that
# `ledare_values` wrote, and (for a variant) its block's built requirements
# (`block`). In the runfiles of what has it in its `data`, as a genrule's
# outputs are.
_block_requirements = rule(
    implementation = _block_requirements_impl,
    attrs = {
        # For a variant: its block's target (`name`).
        "block": attr.label(providers = [LedareBlockInfo]),
        "child_forms_stated": attr.bool(),
        # Raw requirement file (`.txtpb` or `.binpb`), for standalone tests.
        "file": attr.label(allow_single_file = [".txtpb", ".binpb"]),
        # Stage-1 compiled raw requirement file (`name_<pdk>_requirements_file_binary`).
        "file_binary": attr.label(providers = [_BlockProtoBinaryInfo]),
        # Whether the variant states that it has no layout
        # (`layout = False`); one with a layout must be of a block with one.
        "layoutless": attr.bool(),
        # Optional explicit output label (`<name>.binpb`).
        "out": attr.output(),
        "pdk": attr.string(mandatory = True),
        # What errors name: the block/variant and the process.
        "source": attr.string(mandatory = True),
        "sweep": attr.string(),
        # For a block: its `verification`.
        "verification": attr.label(providers = [LedareVerificationInfo]),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_merge_parameters": _MERGE_PARAMETERS,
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
            parameters_message = info.script.parameters_message,
            requirements_message = info.spec_data.requirements_message if info.spec_data else "",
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
    return [
        DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(files = [out, info.generator] + info.parameters_files.values() + info.requirements_files.values()),
        ),
        # The generator's identity's file, for a test that compares two
        # blocks' (ledare/tests/schi_block_test, `generator_identities_test`).
        OutputGroupInfo(generator_identity = depset([info.generator_identity])),
    ]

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
        # for every such child.
        data = [child for child in info.children.values() if child.info.spec_libraries]
        library = ctx.attr._data_spec if data else None
    else:
        library = info.spec_libraries
    if library:
        return _forwarded(library)
    return [DefaultInfo(files = depset()), PyInfo(transitive_sources = depset())]

# The libraries that a block's LedareBlockInfo names for the programs that
# read its spec of data, forwarded (`_forwarded`): with `which` "spec", what
# imports it as a spec's class (`spec_libraries`), which the checks that read
# its hooks, the children test and the sweep import; with "children", what
# makes a class of a direct child's spec of data, where one of its children
# has one, which its children test imports to read the child's use, whatever
# the block's own spec is. Of a block or a variant whose spec is Python's,
# none: its class is the block's code, as a Python child's is its code, which
# the parent's carries. So the block's code carries neither, and an edit of
# the format's crate, which the class's extension links, reruns no program
# that doesn't read the spec, as its layout's generator
# (decisions/specs.md, "A spec of data reaches only the actions that read
# it, ..."). A rule, as a variant's macro can't know its block's spec when
# BUILD files load.
_block_libraries = rule(
    implementation = _block_libraries_impl,
    attrs = {
        # The block's `name` (`name_library` for an unfinished block), or a
        # variant's.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "which": attr.string(mandatory = True, values = ["children", "spec"]),
        "_data_spec": attr.label(default = "//ledare/spec:data_spec", providers = [PyInfo]),
    },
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
    `srcs`.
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

def _child_layout_arguments(children, path, processes = ()):
    """The `--child-layout`, `--child-target`, and `--child-contract` arguments of `children`.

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

    Each `--child-target=<path>|<label>` carries the child's canonical target
    label, and for each process in `processes` where a child publishes a
    checked physical interface, `--child-contract=<path>|<pdk>|<iface>|<ident>`
    carries its validated `PhysicalInterface` and `ExpectedInterfaceIdentity`
    files so in-process drawing validates and caches against the published
    child contract.

    Args:
      children: Dict from a field to its child, as `_children_of` gives it.
      path: The function that gives a File's path as the tool finds it.
      processes: Optional sequence of PDK names whose checked child contracts
        should be emitted alongside `--child-layout`.

    Returns:
      A struct of `args`, a parent's before its children's, `files`,
      those that the diagrams', scripts', and checked contracts' references
      name, and `runfiles`, those carried by their drawing programs.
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
                    child_path = prefix + field
                    reference = _drawer_reference(child.info, path)
                    args.append("--child-layout=%s|%s" % (child_path, reference.reference))
                    args.append("--child-target=%s|%s" % (child_path, str(child.info.label)))
                    files += reference.files
                    runfiles += reference.runfiles
                    for pdk in processes:
                        iface = child.physical_interfaces.get(pdk)
                        ident = child.interface_identities.get(pdk)
                        if (iface == None) != (ident == None):
                            fail("child `%s` (%s) on %s has mismatched physical_interface (%r) and interface_identity (%r)" % (
                                child_path,
                                child.info.label,
                                pdk,
                                iface,
                                ident,
                            ))
                        if iface != None:
                            args.append("--child-contract=%s|%s|%s|%s" % (
                                child_path,
                                pdk,
                                path(iface),
                                path(ident),
                            ))
                            files.extend([iface, ident])
                    below.append((child_path + ".", child.info.children))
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
# module that a fixture's BUILD file writes of it holds it.
_layout_reference = rule(
    implementation = _layout_reference_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
    },
)

def _spec_check(name, block, pdk, shard_count, circuit, layout = None, extraction = None, lvs = None, test_tags = [], stages = DEFAULT_STAGES, tests = [], undrawable = False, base_block_under_test_files = None, child_block_under_test_files = None):
    """A check of `block` against its spec on `pdk`: its reports and its tests.

    Its simulations and its reports come from the block's LedareBlockInfo at
    analysis time, and after layout the cells that it measures from its
    layout's LedareLayoutInfo; what is chosen when BUILD files load, the
    shards, is given here. Before layout it reads nothing of the block's
    layout, and leaves the tests that need the drawn layout to the check
    after layout, so that no layout action is among its inputs
    (decisions/specs.md, "A spec check before layout reads none of the
    block's layout, ..."). The reports are build actions, one a shard, which write a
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
      pdk: The process, one of the block's.
      shard_count: The report's actions.
      circuit: The target's `<name>_<pdk>_schematic_circuit` (LedareCircuitInfo),
        passed to `spec_pool` for the shared Rust block-under-test program.
      layout: The block's `name_<pdk>_layout`, of a check after layout of
        a block with a layout, whose cells the check and its planning
        read; none before layout.
      extraction: The layout's `name_<pdk>_extraction`, whose typed result
        the block under test is made of, for a check after layout.
      lvs: The LVS report of the layout, with `extraction`.
      test_tags: What its tests are tagged beside their check's tag:
        `manual` of a sweep's variant (`_block_checks`).
      stages: The number of its block's schedule's stages, which its pool's
        rounds are declared by (`spec_pool`).
      tests: The tests that it plans and reports alone, `test_<name>`, or
        none of a check of every test (`spec_simulations`' `tests`).
      undrawable: Whether the variant's layout cannot be drawn by design
        (`_block_checks`' `undrawable`), tagging its post-layout spec
        pool `no-pool-gate` beside `manual` so `pool_gate` skips it; refused
        before layout.
      base_block_under_test_files: For a layoutless variant carrying
        `child_forms`, its base block's `<base>_block_under_test_files` target;
        None otherwise.
      child_block_under_test_files: For a layoutless variant carrying
        `child_forms`, dict from child field name to that child's
        `<child>_block_under_test_files` target; None otherwise.

    Returns:
      The label of its reports, `<name>_report`.
    """

    # A block's own check before layout reads none of its layout: only a
    # test's own check of a block under test of its own reads its cells
    # before layout (`rules_for_tests.spec_check_report`).
    if layout and not extraction:
        fail("%s: a block's spec check before layout reads none of its layout, so it takes no `layout` (%s) without `extraction` (decisions/specs.md, \"A spec check before layout reads none of the block's layout, ...\")" % (name, layout))
    if undrawable and not extraction:
        fail("%s: undrawable tags only a post-layout spec check's pool, not a check before layout" % name)
    report = _spec_check_report(
        name,
        block,
        pdk,
        shard_count,
        layout = layout,
        extraction = extraction,
        lvs = lvs,
        test_tags = test_tags,
        stages = stages,
        tests = tests,
        undrawable = undrawable,
        circuit = circuit,
        base_block_under_test_files = base_block_under_test_files,
        child_block_under_test_files = child_block_under_test_files,
    )
    _spec_arguments(
        name = name + "_arguments",
        testonly = True,
        block = block,
        pdk = pdk,
        postlayout = bool(extraction),
        reports = report,
        tags = ["manual"],
        visibility = _package_default(),
    )
    data = ":" + name + "_arguments"
    _check_test(
        "postlayout" if extraction else "spec",
        name = name,
        size = "small",
        main_module = "ledare.spec.reading",
        args = ["@$(rlocationpath " + data + ")"],
        data = [data],
        deps = [Label("//ledare/spec:reading")],
        tags = test_tags,
        visibility = _package_default(),
    )
    return report

def _spec_check_report(name, block, pdk, shard_count, layout = None, extraction = None, lvs = None, test_tags = [], stages = DEFAULT_STAGES, tests = [], dut_module = None, dut_deps = [], undrawable = False, circuit = None, base_block_under_test_files = None, child_block_under_test_files = None):
    """A spec check's simulations and reports, without the spec test.

    With the reports, their own test, `<name>_report_text_test`, which holds
    each report to Python's protobuf's text of what it holds, with which
    the runner's reports were written before the expectation core wrote
    their text (ledare/spec/report_text.py), so that every report that a
    build writes is held to it. As `_spec_check` takes its arguments; it
    returns the label of the reports, `<name>_report`.

    By default, the pool runs the shared Rust program
    (`//ledare/spec/dut:block_under_test`) on `circuit`, declaring no
    per-check `py_binary`. A test of a block's own
    (`rules_for_tests.spec_check_report`) may also supply a custom wrapper
    `dut_module` with `dut_deps` that takes `//ledare/spec/dut:block_under_test`'s
    arguments and invokes it via `//ledare/spec/dut:program` to adjust the
    block's places or derive a diagnostic netlist, which no target of the
    block's draws or extracts. Such a test's check before layout may give
    `layout`, whose fingers' places its block under test takes, and then
    judges the tests that need them, which a block's own check before layout
    leaves to the check after layout (`spec_cells`).
    """
    if undrawable and not extraction:
        fail("%s: undrawable tags only a post-layout spec check's pool, not a check before layout" % name)
    if not circuit:
        fail("%s: a spec check requires `circuit`" % name)

    pool = spec_pool_name(name)
    pool_kwargs = {
        "tests": tests,
    } if tests else {}
    pool_kwargs["circuit"] = circuit
    if base_block_under_test_files != None:
        pool_kwargs["base_block_under_test_files"] = base_block_under_test_files
    if child_block_under_test_files:
        pool_kwargs["child_block_under_test_files"] = child_block_under_test_files
    if base_block_under_test_files != None or child_block_under_test_files:
        pool_kwargs["splice"] = Label("//ledare/spec/dut:splice")
    if dut_module:
        dut = name + "_block_under_test"
        py_binary(
            python_version = PYTHON_VERSION,
            name = dut,
            testonly = True,
            main_module = dut_module,
            deps = dut_deps,
            tags = ["manual"],
            visibility = _package_default(),
        )
        pool_kwargs["dut"] = ":" + dut
    elif dut_deps:
        fail("%s: `dut_deps` requires `dut_module`" % name)

    spec_pool(
        name = pool,
        stages = stages,
        testonly = True,
        block = block,
        pdk = pdk,
        layout = layout,
        extraction = extraction,
        lvs = lvs,
        tags = ["manual", "no-pool-gate"] if undrawable else ["manual"],
        visibility = _package_default(),
        **pool_kwargs
    )
    report = name + "_report"
    spec_report(
        name = report,
        testonly = True,
        block = block,
        simulations = ":" + pool,
        shards = shard_count,
        tags = ["manual"],
        visibility = _package_default(),
    )
    _check_test(
        "postlayout" if extraction else "spec",
        name = name + "_report_text_test",
        size = "small",
        main_module = "ledare.spec.report_text",
        args = ["$(rlocationpaths :" + report + ")"],
        data = [":" + report],
        deps = [Label("//ledare/spec:report_text")],
        tags = test_tags,
        visibility = _package_default(),
    )
    return ":" + report

def _spec_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    reports = ctx.files.reports
    listed = _listed_arguments(ctx, info, pdk, ["postlayout"]) if ctx.attr.postlayout else struct(args = [], files = [])
    reasons = _estimate_reasons(ctx, info, [pdk], "spec")
    out = _arguments_file(
        ctx,
        [_rlocationpath(ctx, report) for report in reports] +
        listed.args +
        reasons.args,
    )
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + reports + listed.files + reasons.files),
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
    return _distinct([child.same_package_label(child.name + "_cells") for child in children.values()])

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
    return _distinct([child.same_package_label(child.name + "_schematic_circuits") for child in children.values()])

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
    return _distinct([child.same_package_label(child.name + "_schematic_views") for child in children.values()])

def _children_block_under_test_files(children):
    """The children's `name_block_under_test_files` targets, keyed by field.

    Args:
      children: Dict from a field of the parent's parameters to the child's
        target.

    Returns:
      Dict from each field to that child's `name_block_under_test_files` label.
    """
    return {
        field: child.same_package_label(child.name + "_block_under_test_files")
        for field, child in children.items()
    }

def _children_matching_evidence(children, pdk):
    """The children's `name_<pdk>_matching_evidence` targets, keyed by field.

    Args:
      children: Dict from a field of the parent's parameters to the child's
        target.
      pdk: Process name.

    Returns:
      Dict from each field to that child's `name_<pdk>_matching_evidence`
      label.
    """
    return {
        field: child.same_package_label(child.name + "_" + pdk + "_matching_evidence")
        for field, child in children.items()
    }

def _children_child_baselines(children, pdk):
    """The children's `name_<pdk>_child_baselines` targets, keyed by field.

    Args:
      children: Dict from a field of the parent's parameters to the child's
        target.
      pdk: Process name.

    Returns:
      Dict from each field to that child's `name_<pdk>_child_baselines` label.
    """
    return {
        field: child.same_package_label(child.name + "_" + pdk + "_child_baselines")
        for field, child in children.items()
    }

def _distinct(labels):
    """`labels`, Labels, without repeats, in their order.

    A list of labels in an attribute must have none: a parent's two children
    can be one target, and a block's `deps` can name a child.
    """
    return list({label: None for label in labels})

def _exceptions_text(exceptions, here):
    """`exceptions` as the BUILD file writes it, or None.

    A `.txtpb` file by its name, a `ledare_exceptions` target as `:name`, as
    the macros tell the two apart by the extension, for the messages that
    name it.
    """
    if exceptions == None:
        return None
    return written(exceptions, here, file = exceptions.name.endswith(".txtpb"))

def _check_exceptions(name, processes, exceptions, unfinished, here):
    """Validate `exceptions` and `unfinished` attributes at BUILD load time."""
    seen = {}
    for pdk in unfinished:
        if pdk in seen:
            fail("unfinished: %s lists %s more than once" % (name, pdk))
        seen[pdk] = True
        if pdk not in processes:
            fail("unfinished: %s names %s, which isn't one of its processes (%s)" % (name, pdk, ", ".join(processes)))
    if exceptions == None:
        if unfinished:
            fail("unfinished: %s sets unfinished without exceptions: set exceptions" % name)
        return
    if not in_package(exceptions, here):
        fail("exceptions: %s's exceptions (%r) must be a file or a ledare_exceptions target in this package (//%s)" % (name, _exceptions_text(exceptions, here), here.package))

def _facts_and_extraction(name, processes, has_layout, has_spec, unfinished, exceptions, pdks = None, known_pdks = None, base_facts = None, testonly = None, tags = []):
    """Declare a block's or a variant's facts, and its exceptions' extraction.

    Every target has `name_facts`, which a `ledare_exceptions` that lists it
    reads, and `name_exceptions_extract`, of the exceptions that it names,
    a file or a `ledare_exceptions` target, or of none, whose files of
    Ledare's estimates are then empty.

    Args:
      name: The block's or the variant's name.
      processes: Its processes.
      has_layout: Whether it has a layout.
      has_spec: Whether it has a spec.
      unfinished: The processes on which it is declared unfinished.
      exceptions: The exceptions that it names, or None.
      pdks: Dict from process name to `ledare_pdk` label, for a block.
      known_pdks: Sorted list of all keys in the block's `pdks` table.
      base_facts: Label of the base block's `<base>_facts`, for a variant or
        sweep.
      testonly: True where its targets are `testonly`, a sweep's
        (`ledare_sweep`), or None for the package's default.
      tags: Optional tags for the declared targets (e.g. `["manual"]` for
        test-only manual variants).

    Returns:
      The label of its extraction.
    """
    _facts(
        name = name + "_facts",
        testonly = testonly,
        base_facts = base_facts,
        target = name,
        processes = processes,
        known_pdks = known_pdks or [],
        pdks = pdks or {},
        has_layout = has_layout,
        has_spec = has_spec,
        unfinished = unfinished,
        exceptions = str(exceptions) if exceptions != None else "",
        tags = tags,
        # A `ledare_exceptions` target, a `ledare_variant` or a `ledare_sweep`,
        # symbolic macros of //ledare, name it by a label that they derive,
        # which is checked from //ledare.
        visibility = [Label("//ledare:__pkg__")] + _private(),
    )
    _exceptions_extract(
        name = name + "_exceptions_extract",
        testonly = testonly,
        exceptions = exceptions,
        facts = ":" + name + "_facts",
        tags = tags,
        visibility = _private(),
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

# Every target that the macros make states its visibility, with the calling
# package in it, as a symbolic macro's target is visible to what it states
# alone, and to //ledare's package, where the macros are defined, which
# names it by a label that it derives (proposals/done/symbolic_block_macros.md,
# "Visibility"; decisions/blocks.md, "Internal framework targets default to
# `//ledare:internal`, ..."). These give it, and the macros' own
# `visibility`, which Bazel gives with the calling package in it, the
# package's default where the BUILD file states none.

def _private():
    """The visibility of a target that only its own package uses.

    The calling package, which a legacy macro's `//visibility:private`
    target's own package was.
    """
    return [native.package_relative_label(":__pkg__")]

def _package_default():
    """The visibility of a target that takes its package's default.

    `native.package_default_visibility()`, which in a symbolic macro holds
    the calling package too.
    """
    return native.package_default_visibility()

def _library(name, package, visibility, spec = True, unsimulated = {}, unfinished = [], exceptions = None, testonly = None, processes = []):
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
      exceptions: The target's exceptions as its BUILD file writes it
        (`_exceptions_text`), if any.
      testonly: True where its targets are `testonly`, a sweep's variant's,
        or None for the package's default.
      processes: Processes on which `<name>_library_<pdk>_child_baselines`
        and `<name>_library_<pdk>_matching_evidence` aliases are forwarded to
        `:<name>_<pdk>_child_baselines` and `:<name>_<pdk>_matching_evidence`.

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
        reasons.append("has no spec, so nothing can judge it, and no other block can use it until it has one; see verification in its BUILD.bazel")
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
        testonly = testonly,
        reason = reason,
        # Not built by `bazel build //...`, only by what needs it.
        tags = ["manual"],
        visibility = visibility,
    )

    # And its code without its layout's, which another block would use as it
    # would `name`, and `name_library_schematic` is.
    _unusable(
        name = name + "_schematic",
        testonly = testonly,
        reason = reason.replace(":%s.)" % library, ":%s_schematic.)" % library),
        tags = ["manual"],
        visibility = visibility,
    )

    # Alias `<name>_library_facts` to `<name>_facts` so a variant or sweep
    # naming `:<name>_library` finds its base's facts by `<block>_facts`.
    native.alias(
        name = library + "_facts",
        actual = ":" + name + "_facts",
        testonly = testonly,
        visibility = [Label("//ledare:__pkg__")] + _private(),
    )

    # Alias `<name>_library_block_under_test_files` to `<name>_block_under_test_files`
    # so a variant or sweep naming `:<name>_library` finds its base's files
    # by `<block>_block_under_test_files`. Manual so wildcard builds skip it.
    native.alias(
        name = library + "_block_under_test_files",
        actual = ":" + name + "_block_under_test_files",
        testonly = True,
        tags = ["manual"],
        visibility = [Label("//ledare:__pkg__")] + _UNFINISHED_USERS + _private(),
    )

    # Alias `<name>_library_<pdk>_child_baselines` to `<name>_<pdk>_child_baselines`
    # and `<name>_library_<pdk>_matching_evidence` to
    # `<name>_<pdk>_matching_evidence` so a variant or sweep naming
    # `:<name>_library` finds its base's by `<block>_<pdk>_child_baselines`
    # and `<block>_<pdk>_matching_evidence`. Manual so wildcard builds skip
    # them.
    for pdk in processes:
        for suffix in ("_child_baselines", "_matching_evidence"):
            native.alias(
                name = library + "_" + pdk + suffix,
                actual = ":" + name + "_" + pdk + suffix,
                testonly = True,
                tags = ["manual"],
                visibility = [Label("//ledare:__pkg__")] + _UNFINISHED_USERS + _private(),
            )
    return library, _UNFINISHED_USERS + _private()

# The implementation of `ledare_block`, whose `doc` says what it makes.
def _ledare_block_impl(
        name,
        visibility,
        srcs,
        schematic,
        parameters_message,
        verification,
        pdks,
        parameters_files,
        requirements_files,
        processes,
        layout,
        layout_edit,
        interface_declarations,
        exceptions,
        unfinished,
        unsimulated,
        children,
        deps,
        size,
        shard_count,
        simulation_stages,
        layout_golden,
        subcell_depth,
        golden_spdx,
        pex,
        manual_tests = False,
        **kwargs):
    if kwargs:
        fail("%s: no block takes %s" % (name, ", ".join(sorted(kwargs))))

    # `_manual_block` inherits `ledare_block`'s attributes, so omitted attributes
    # arrive as `None`. Default only `None` so explicit invalid values are still
    # rejected downstream.
    srcs = [] if srcs == None else srcs
    parameters_message = "" if parameters_message == None else parameters_message
    parameters_files = {} if parameters_files == None else parameters_files
    requirements_files = {} if requirements_files == None else requirements_files
    processes = [] if processes == None else processes
    interface_declarations = {} if interface_declarations == None else interface_declarations
    unfinished = [] if unfinished == None else unfinished
    unsimulated = {} if unsimulated == None else unsimulated
    children = {} if children == None else children
    deps = [] if deps == None else deps
    size = "small" if size == None else size
    shard_count = 1 if shard_count == None else shard_count
    simulation_stages = 1 if simulation_stages == None else simulation_stages
    subcell_depth = 1 if subcell_depth == None else subcell_depth

    # No block's name ends in `_library`, which names an unfinished one's
    # library (`library_name_problem`).
    problem = library_name_problem(name)
    if problem:
        fail(problem)

    # The block's own label, of the calling package, from which the checks
    # below tell a label of its package and write one as its BUILD file
    # does (`written`).
    here = native.package_relative_label(name)
    of_processes = processes_of(name, {
        "parameters_files": parameters_files,
        "processes": processes,
        "requirements_files": requirements_files,
    }, pdks = pdks)
    if of_processes.problem:
        fail(of_processes.problem)
    processes = of_processes.processes

    # Its schematic file, of which its `name` writes its generator file
    # (`_block`), the block's own, also where another block of the package
    # names the file.
    problems = schematic_problems(name, schematic, parameters_message, here)
    if problems:
        fail("\n".join(problems))
    package = native.package_name()
    if not verification:
        if requirements_files:
            fail("requirements_files: %s has no verification, whose requirements message they would be" % name)
    if simulation_stages < 1:
        fail("simulation_stages: %s's simulation_stages is %d, not a positive int" % (name, simulation_stages))
    spec = verification != None

    if interface_declarations:
        if not layout:
            fail("interface_declarations: %s has no layout" % name)
        unknown = [p for p in interface_declarations if p not in processes]
        if unknown:
            fail("interface_declarations: %s lists processes %r not in %r" % (name, unknown, processes))

    # Its layout, a stick diagram or a procedural layout (`layout`), told
    # apart by its extension. Its BUILD file fails to load
    # where `layout` is neither a `.stk` nor a `.stk.star` file of its package
    # (`layout_problem` in ledare/layout_file.bzl). A schematic is a
    # `.schi` or a `.schi.star` file, so no layout is its schematic too.
    problem = layout_problem(name, layout, here)
    if problem:
        fail(problem)
    diagram = layout if layout and layout.name.endswith(".stk") else None
    layout_script = layout if layout and layout.name.endswith(".stk.star") else None
    has_layout = layout != None
    problem = pex_problem(name, has_layout, pex)
    if problem:
        fail(problem)
    if layout_edit and not diagram:
        fail("%s: layout_edit = %s edits what its stick diagram drew, but its layout is no diagram: give it `layout = \"<block>.stk\"`" % (name, json.encode(written(layout_edit, here, file = False))))

    _check_exceptions(name, processes, exceptions, unfinished, here)
    exceptions_text = _exceptions_text(exceptions, here)
    check_unsimulated(name, unsimulated, spec = spec)
    golden_problem = layout_golden_problem(name, has_layout, layout_golden, golden_spdx, here)
    if golden_problem:
        fail(golden_problem)

    # The levels of a stick diagram's or a procedural layout's subcells,
    # which its layout targets' chains declare (`_block`, which refuses a
    # depth below 1).
    if subcell_depth != 1 and not diagram and not layout_script:
        fail("subcell_depth: %s's layout is no stick diagram or procedural layout, whose subcells it would bound: give it with `layout = \"<block>.stk\"` or `layout = \"<block>.stk.star\"` alone" % name)

    required = sorted(requirements_files)
    if required and required != sorted(processes):
        fail("requirements_files: %s has parameters on %s, but requirements on %s" % (
            name,
            ", ".join(sorted(processes)),
            ", ".join(required),
        ))

    # Its `visibility`, which Bazel gives with the calling package in it,
    # and the package's default where the BUILD file states none, as the
    # targets that take it state it.
    library, library_visibility = _library(
        name,
        package,
        visibility,
        spec = spec,
        unsimulated = unsimulated,
        unfinished = unfinished,
        exceptions = exceptions_text,
        processes = processes,
    )
    exceptions_extract = _facts_and_extraction(
        name,
        processes,
        has_layout,
        spec,
        unfinished,
        exceptions,
        pdks = {pdk: pdks[pdk] for pdk in processes},
        known_pdks = sorted(pdks),
    )

    # The descriptor set of the protos of the block's code, its parameters
    # message's among them, which types its stick diagram's formulas and
    # its schematic file's reading of its parameters, as the build compiled
    # them, so that no block code runs to read them. Gathered from its `deps`
    # and children (plus `//ledare:parameters_py_pb2` when `parameters_message`
    # is `ledare.NoParameters`, since `_FRAMEWORK_DEPS` brings it into
    # `name_code` and forbids repeating it in `deps`), as its `name` writes
    # its generator file from the set.
    no_parameters_deps = [Label("//ledare:parameters_py_pb2")] if parameters_message == "ledare.NoParameters" else []
    _parameters_descriptors(
        name = name + "_parameters_descriptors",
        deps = _distinct(deps + list(children.values()) + no_parameters_deps),
        visibility = _private(),
    )

    # Each PDK's deterministic binary parameters (`.binpb`), which every
    # target of the block uses, and its tests and tools read through its
    # description (`name_description`).
    raw_parameters_files = dict(parameters_files)
    code = ":" + name + "_code"
    parameters_files = _merged_parameters(
        name,
        package,
        processes,
        parameters_files,
        parameters_message,
        ":" + name + "_parameters_descriptors",
        children,
        has_layout,
        library_visibility,
    )

    # The programs that the block's generator runs, its schematic file's
    # front end's and the finish's (proposals/done/procedural_schematics.md,
    # "The switch"; proposals/done/schematic_format.md, "The build"), whose
    # paths in the runfiles its generator file holds: in the runfiles of its
    # code, which every program that builds its schematic carries, with the
    # Python modules of its protos.
    script_data = [
        FINISH,
        SCHEMATIC_KINDS[schematic_kind(schematic)].front_end,
    ]

    # The block's code, which `name` forwards, and which the binaries that
    # `name` names import: `name` depends on them, so they can't depend on
    # it. A parent's children are among its dependencies, so that an
    # unfinished one fails the parent's `name`, with its reason.
    py_library(
        name = name + "_code",
        srcs = sorted(srcs, key = str),
        data = script_data,
        deps = _distinct(deps + list(children.values())) + _FRAMEWORK_DEPS,
        # A block's code may name a PDK, which the pdk_names aspect reads in
        # Ledare's other Python (ledare/lint/pdk_names.bzl).
        tags = [BLOCK_CODE],
        visibility = _private(),
    )

    # And with its children's `name_schematic`, which `name_schematic`
    # forwards.
    py_library(
        name = name + "_schematic_code",
        srcs = srcs,
        data = script_data,
        deps = _distinct(deps + [_schematic_of(child) for child in children.values()]) + _FRAMEWORK_DEPS,
        # Block code, as `name_code` is.
        tags = [BLOCK_CODE],
        visibility = _private(),
    )

    requirement_targets = _requirements(
        name,
        package,
        processes,
        requirements_files,
        verification,
        library_visibility,
    ) if spec else {}

    raw_requirements_files = dict(requirements_files)

    # The block: its code, and what its checks are built from.
    _block(
        name = library,
        deps = [code],
        block = "//%s:%s" % (package, name),
        children = children,
        children_cells = _children_cells(children) if has_layout else [],
        children_circuits = _children_circuits(children),
        children_views = _children_views(children) if schematic_kind(schematic) == ".schi" else [],
        verification = verification,
        layout_edit = layout_edit,
        diagram = diagram,
        subcell_depth = subcell_depth,
        layout_script = layout_script,
        diagram_descriptors = ":" + name + "_parameters_descriptors" if layout else None,
        interface_declarations = interface_declarations,
        script = schematic,
        script_descriptors = ":" + name + "_parameters_descriptors",
        parameters_message = parameters_message,
        processes = processes,
        parameters_files = parameters_files,
        requirements_files = requirement_targets,
        exceptions = exceptions_extract,
        facts = ":" + name + "_facts",
        pex = pex_of(has_layout, pex),
        unsimulated = unsimulated,
        stages = simulation_stages,
        visibility = library_visibility,
    )
    _schematic(
        name = library + "_schematic",
        block = ":" + library,
        deps = [":" + name + "_schematic_code"],
        visibility = library_visibility,
    )

    # The libraries of its verification's measurement types, which its
    # sweep and its variants' run in their process, and none of its other
    # programs carries, forwarded, as a variant names its block's by its
    # name; a variant's are its block's.
    if spec:
        _verification_measurement_types(
            name = name + "_measurement_types",
            verification = verification,
            visibility = visibility,
        )

    # Every check of the block, and its sweep, made from the block's target
    # and what is chosen here, when BUILD files load, as a variant's are made
    # in any package (`ledare_variant`).
    _block_checks(
        name = name,
        block = ":" + library,
        processes = processes,
        layout = has_layout,
        layout_file = layout,
        spec = spec,
        golden = layout_golden,
        golden_spdx = golden_spdx,
        size = size,
        shard_count = shard_count,
        unfinished = unfinished,
        exceptions = exceptions_text,
        visibility = library_visibility,
        cells_visibility = visibility,
        unsimulated = unsimulated,
        drawn_schematic = schematic_kind(schematic) == ".schi",
        raw_parameters_files = raw_parameters_files,
        raw_requirements_files = raw_requirements_files,
        stages = simulation_stages,
        manual = manual_tests,
        swept = manual_tests,
        children = children,
        interface_declarations = interface_declarations,
        pex = pex_of(has_layout, pex),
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
        args = [
            "--description=$(rlocationpath :%s_description_file)" % name,
            "--pdk-descriptors-file=$(rlocationpath :%s_facts)" % name,
        ] + [
            "--circuit=%s=$(rlocationpath :%s_%s_schematic_circuit.binpb)" % (pdk, name, pdk)
            for pdk in processes
        ],
        data = [
            ":%s_description_file" % name,
            ":%s_facts" % name,
        ] + [":%s_%s_schematic_circuit.binpb" % (name, pdk) for pdk in processes],
        deps = [
            ":" + name + "_description",
            Label("//ledare/schematic/procedural:generator_circuits"),
        ],
        tags = ["manual"] if manual_tests else [],
        visibility = _package_default(),
    )

    # The block's own sources have no side effects.
    _check_test(
        "purity",
        name = name + "_purity",
        size = "small",
        main_module = "ledare.lint.purity",
        args = ["$(rootpaths %s)" % src for src in srcs],
        data = srcs,
        deps = [Label("//ledare/lint:purity")],
        tags = ["manual"] if manual_tests else [],
        visibility = _package_default(),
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
            )
            for pdk in processes
        }
        py_binary(
            python_version = PYTHON_VERSION,
            name = name + "_stick_edit",
            main_module = "ledare.layout.stick.edit",
            # The diagram's path from the workspace's root, which the
            # edit reads and writes in the workspace that `bazel run` runs
            # in, and, of a block of another module, its repository, whose
            # sources aren't there, which the edit refuses.
            args = [
                "--source=" + _workspace_path(layout),
            ] + _repository_arguments(layout) + [
                "--stick-edit=$(rlocationpath %s)" % stick_edit,
                "--descriptors=$(rlocationpath :%s_parameters_descriptors)" % name,
                "--message=" + parameters_message,
                "--pdks=" + ",".join(processes),
                "--pdk-descriptors=$(rlocationpath %s)" % pdk_descriptors,
                "--pdk-descriptors-file=$(rlocationpath :%s_facts)" % name,
            ] + [
                "--variant=%s:%s:%s" % (name, pdk, ":".join([
                    "$(rlocationpath %s)" % f
                    for f in (found.parameters, found.circuit, found.images)
                ]))
                for pdk, found in files.items()
            ],
            data = [
                ":%s_facts" % name,
                ":%s_parameters_descriptors" % name,
                pdk_descriptors,
                stick_edit,
            ] + [
                f
                for found in files.values()
                for f in (found.parameters, found.circuit, found.images)
            ],
            deps = [Label("//ledare/layout/stick:edit")],
            visibility = _package_default(),
        )

ledare_block = macro(
    doc = """An IC block: its code, and tests that check it against its spec.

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
  (`//framework_tests/private/...`) can use. Its other targets keep their
  names, `name_...`, so no block's `name` ends in `_library`.
* `name_schematic`: the block's code with its children's
  `name_schematic`, `name_schematic_code`, forwarded with its
  LedareBlockInfo, on which the programs of its checks that draw
  nothing depend; `name_library_schematic` where `name` is
  `name_library`, as `name_schematic` then fails to build too.
* `name_code`: the py_library of the block's code, private to the
  package, which `name` forwards. Neither `name_code` nor
  `name_schematic_code` carries its verification's files nor the
  libraries that import them as a spec's class, which reach only the
  actions that read them (decisions/specs.md, "A spec of data reaches
  only the actions that read it, ..."): its verification's
  `name_spec_deps`, which its LedareBlockInfo names and the programs
  that read the spec depend on, through `name_spec_libraries`
  (`_block_libraries`).
* `name_measurement_types`: with a verification, its measurement
  types' libraries, which the block's sweep runs in its process
  (ledare/spec/data_run.py), the verification's
  `name_measurement_types`, forwarded.
* `name_<pdk>`: for each of the block's PDKs, the keys of
  `parameters_files` and `processes`, unless the block has no spec, a
  test that the block meets its spec on that PDK, with its
  requirements for that PDK (`name_<pdk>_requirements`). It reads the
  check's reports, `name_<pdk>_report`, build actions (one a shard,
  `name_<pdk>_report_<shard>.txtpb`) that build the block for that
  PDK and check it against the spec, writing a SpecReport textproto
  whether or not it meets it, the runner's; the test prints each failed
  measurement and error, and fails on any (ledare/spec/reading.py).
  It reads nothing of the block's layout: with a layout, it leaves
  each test that needs the drawn layout, one that reads its size
  (`layout().area`, `layout().width`) or measures under the
  gradients across the die, which shift each finger by its place in
  the drawn cell, to `name_<pdk>_postlayout`, and passes saying so,
  so that it builds, and runs no later, whether or not the layout
  draws (decisions/specs.md, "A spec check before layout reads none
  of the block's layout, ..."), and without one leaves them Unchecked, as
  nothing of it is drawn. Rules build its simulations
  (`name_<pdk>_simulations`) and its reports from the LedareBlockInfo
  of `name`, or of `name_library` for an unfinished block.
* `name_<pdk>_requirements`: for each PDK, the deterministic binary proto
  (`name_<pdk>_requirements.binpb`) that every target of the block reads,
  built by `//ledare/params:merge_parameters --kind=requirements` from
  Stage-1 compiled `requirements_files` (if any), after checking
  required fields, bounds, and quantities against the spec's
  requirements message, or from none, which only a spec of
  `NoRequirements` accepts.
* `name_<pdk>_requirements_binary`: alias to `name_<pdk>_requirements`
  (when the block has a spec).
* `name_<pdk>_parameters`: for each PDK, the block's deterministic binary
  proto (`name_<pdk>_parameters.binpb`), as its targets use them: built by
  `//ledare/params:merge_parameters --kind=parameters` from Stage-1
  compiled `parameters_files` (if any) with a parent's children's
  `.binpb` parameters filled in, so that a comment-only edit of the raw
  `.txtpb` reruns Stage 1 alone.
* `name_<pdk>_parameters_binary`: alias to `name_<pdk>_parameters`.
* `name_<pdk>_parameters_file_binary` and
  `name_<pdk>_requirements_file_binary`: for each PDK that provides a
  raw `parameters_files` or `requirements_files` `.txtpb` input (and a
  declared `parameters_message` or `verification`), Stage 1 compiling that raw
  `.txtpb` input to deterministic binary (`name_<pdk>_parameters_file.binpb`,
  `name_<pdk>_requirements_file.binpb`) via `tools/proto/binary_proto.bzl`
  with `allow_partial = True` and `allow_extensions = True` (or passing
  through a `.binpb` input via symlink, as one that `ledare_values`
  wrote), shared by Stage 2 and `name_<pdk>_parameters_view`.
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
* `name_description`: the block's description, for the tests and tools
  that read its generator and its parameters and requirements, with
  ledare/block.py: `block.load("//<package>:<name>")`, whose
  `generator` builds its schematic, and whose `processes`,
  `parameters(process, <class>)` and `requirements(process, <class>)`,
  each a message of its own, read from the built file on each call, of
  the class that the caller names, and `parameters_file(process)` and
  `requirements_file(process)`, the files in the runfiles, for a tool
  that reads a file, read the block's built files (a block without a
  spec has no requirements). It is a library of the block's code and
  the loader, with `name_description.binpb` in its runfiles, which a
  rule, `name_description_file`, writes from the LedareBlockInfo of
  `name` (`name_library` for a block that isn't finished), naming its
  generator file and its built parameters and requirements on each
  process, which it carries too. It is testonly, as no block's code
  may read files (the purity test refuses the loader's import too), and
  its visibility is `name`'s, or for a block that isn't finished,
  `name_library`'s.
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
  `name_generator.binpb`, which `name` writes, the block's generator
  file, which the framework's programs, the drawers and its
  description read (ledare/schematic/procedural/generator_file.rs),
  the block's own also where another block of the package names the
  file, which the loader makes one generator of (ledare/block.py); and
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
  choices.proto); `name_stick_edit`, a binary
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
* `name_<pdk>_child_baselines`: for each PDK, a `testonly`, `manual` target
  with the block's visibility exposing `LedareChildBaselinesInfo` (this
  target's reason-free `EffectiveInputs`, its `LedareSignoffReportsInfo` when
  laid out or `None` when layoutless, its sign-off arguments for tree runs,
  and its merged effective children's baselines).
* `name_<pdk>_matching_index`: for each PDK, a private `testonly`, `manual`
  target whose action (`LedareMatchingIndex`,
  ledare/signoff/matching:matching_index) writes the target's tested index,
  a binary MatchingIndex: its label, the top of the cells that
  `name_<pdk>_layout` drew, by its name and fingerprint (none when
  layoutless), and its effective children's labels.
* `name_<pdk>_matching_evidence`: for each PDK, a `testonly`, `manual` target
  with the block's visibility exposing `LedareMatchingEvidenceInfo` (its
  tested index, those of every target below it, its merged effective
  children's, and, when laid out, the matching evidence that
  `name_<pdk>_matching_report` writes beside its report), which its parents'
  matching reports read, for laid-out and layoutless targets alike.
* `name_<pdk>_signoff_tree`: for each PDK, a `manual` test (outside
  `name_signoff_tests` and `//blocks:signoff_tests`) running
  `//ledare/signoff/judge` in `--tree` mode once for every distinct target in
  the effective hierarchy (deduplicated by canonical `Label`), judging laid-out
  targets with their layout judge and layoutless targets with their
  circuit-only judge.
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
  Verification, and Signoff — under one top-level tab bar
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

Without a layout, also for each PDK, the circuit-only sign-off of its circuit
from its schematic (decisions/signoff.md, "A target without a layout has a
circuit-only sign-off, ..."):

* `name_<pdk>_circuit_signoff_reports`: the runs of the tools of the PDK's
  list that have a circuit's mode (`circuit_mode`), as
  `name_<pdk>_signoff_reports` runs them of a layout, of
  `name_<pdk>_schematic_circuit`: the circuit's sign-off, and the checks
  that read the electromigration check's pool and no drawn cells, the pool
  planned from that circuit (`name_<pdk>_electromigration_simulations`).
* `name_<pdk>_circuit_signoff`: the sign-off judge's test of them, by what
  the target's `exceptions` file lists, as `name_<pdk>_signoff` judges a
  layout's.

With a layout, also for each PDK:

* `name_<pdk>_layout`: the layout, `name_<pdk>.gds`, and its cells as
  data, `name_<pdk>_cells.binpb` (a binary Library, whose cells report
  the dummy transistors they draw); the golden test's canonical form
  of it, `name_<pdk>_drawing.binpb` (a binary Drawing,
  ledare/layout/golden.proto); and its circuit,
  `name_<pdk>_circuit.binpb` (a binary Package). A rule draws it from
  the diagram or the script at the parameters on the PDK, which it reads
  from `name`'s LedareBlockInfo, and returns them (and the drawn circuit
  for LVS's reference netlist) as LedareLayoutInfo
  (ledare/layout/layout.bzl), from which the rules below read them:
  the checks that measure the layout read what it drew rather than
  drawing it again, and a layout that can't be drawn fails it and
  them.
* `name_<pdk>_lvs_report`: LVS of the layout against the schematic, two
  build actions: writing the reference netlist that LVS compares the
  layout with, `name_<pdk>.spice` (the schematic's with the cells'
  dummies and each MIM capacitor that its cell turns a quarter with its
  width and length swapped; see ledare/layout/dummies.py and
  devices/turned.rs), and running LVS to write its LvsReport,
  `name_<pdk>_lvs_report.binpb`, and netgen's report,
  `name_<pdk>_lvs.report`. It succeeds whether or not they match.
* `name_<pdk>_signoff_reports`: the block's sign-off reports on the PDK,
  an action, or a few, of each run of a tool that the PDK's list names
  (`PdkInfo.checks`), each writing its report whether or not the layout
  passes, with an output group of each key that a run answers, named by
  the key, and every run's report as its default outputs
  (ledare/signoff_reports.bzl). Of the toolbox's tools: DRC with the
  decks that the PDK's descriptor names, two build actions, the DRC
  package's run of its decks and the adapting of its report
  (ledare/signoff/drc's `drc_adapt`): its DrcReport,
  `name_<pdk>_drc_report.binpb`, with each deck, its kind and
  options and what each found, its rules by their names, and
  KLayout's report of where each violation is,
  `name_<pdk>_drc_files/drc.lyrdb`, which fails, with the decks' logs,
  where a deck does; the sign-off checks, `name_<pdk>_signoff_report.binpb`;
  and the checks that read the electromigration check's pool, below.
* `name_<pdk>_lvs`: a test that the layout passes LVS (the tests' Rust
  program, ledare/signoff/reading_tests). It reads its report
  (`name_<pdk>_lvs_report`), prints it, and writes it as an LvsReport
  textproto to the test's undeclared outputs, with netgen's report. A rule
  writes its arguments (`name_<pdk>_lvs_arguments`) from LVS's
  LedareLvsInfo.
* `name_<pdk>_extraction`: the netlist extracted from the layout, with
  parasitic capacitances and wire resistance, and with the schematic's
  net names, the extraction's typed result, `name_<pdk>_extraction.binpb`.
  It runs at the same time as LVS.

Each of the checks below is a build action, a run of
`name_<pdk>_signoff_reports` (or, for Ledare's own invariants, the symmetry
and matching checks' own targets), that writes its report, binary, whether or
not the layout passes, without what the block lists, and a small test that
reads it (the sign-off judge, `//ledare/signoff/judge`, for every entry of
the PDK's list, and `//ledare/signoff/reading_tests` for LVS, symmetry and
matching: programs that contain no action's code and that no action's
contains), judges it by what the block lists in its `exceptions` file, prints
it and writes its reports as textproto to the test's undeclared outputs; so
each check runs once, for its test and for anything else that reads its
report, and editing what the block lists reruns only the test. The actions
run on one CPU, with no deadline of their own: a command's outer timeout
stops one that hangs (decisions/signoff.md, "Every check of a layout is a
build action that writes its report, ...").

* `name_<pdk>_signoff`: a small test (`//ledare/signoff/judge`) that judges
  every entry of the PDK's check list (`PdkInfo.list`) in list order against
  the runs of `name_<pdk>_signoff_reports` (DRC and decked hazards such as
  `antenna`, the geometric and circuit sign-off hazards such as tap distance
  and well bias, and the pool checks such as electromigration, voltages,
  resistor currents, high-voltage wells, poly currents, narrow poly, hot
  carriers and diode bias), by what the target's `exceptions` file lists and
  the block's estimate reasons and transient figures. It writes one JUnit
  `<testcase>` per entry of the PDK's list (marking unimplemented, spec-held
  and opted-out entries skipped) and honours `--test_filter=<key>` (a filter
  naming no key of the PDK's list judges nothing and passes). A rule writes
  its arguments (`name_<pdk>_signoff_arguments`) from `name_<pdk>_signoff_reports`
  and the LedareBlockInfo of `name`.
* `name_<pdk>_symmetry`: a test of explicit electrical intents: equality of
  mirror-related parasitics where ParasiticSymmetry requests it, and the
  wiring drops/coupling requested for matched groups, the drops at the
  typical DC state that the spec declares (see ledare/signoff/symmetry/mirror.py),
  but for the shortfalls that `known_violations` lists for `symmetry` and
  `drops`; or, where its target's `unchecked` names `drops`, with the drops
  unchecked. It reads the SymmetryReport of `name_<pdk>_symmetry_report`,
  which says what the spec declares, which the test holds the opt-out to.
  Rules build the check's simulations (`name_<pdk>_symmetry_simulations`),
  which its planner plans (ledare/signoff/symmetry:plan), its
  readings (`name_<pdk>_symmetry_readings`, of
  ledare/signoff/symmetry:read), and its report, which the check's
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
  (ledare/signoff/matching:matching_report) writes, and beside it the
  block's matching evidence of the same measurement, which
  `name_<pdk>_matching_evidence` gives its parents. A placed block's shortfall that
  the cell its own matching test checks has by itself is that test's;
  the check knows those cells from the tested indices of the block
  (`name_<pdk>_matching_index`) and of every target below it, from its
  children's `name_<pdk>_matching_evidence`, and compares a direct child's
  placed groups with that child's own evidence, which it reads of its
  direct children alone, taking their same wiring from it as it stands.
  The test fails for a cell placed
  that another block's code made and that no test of its own checks,
  which only a module of the block's own code may be, the check knowing
  whose code each is from those blocks, as the children test does.
  Rules write the report's arguments from the LedareBlockInfo of `name`,
  the indices and the layout's LedareLayoutInfo, and the test's
  (`name_<pdk>_matching_arguments`) from the report and the
  LedareBlockInfo of `name`.
* `name_<pdk>_postlayout`: the spec test, with the extracted netlist as the
  block under test. If the layout doesn't pass LVS, it fails to build,
  without simulating: its planning and reports fail, naming the LVS
  test (decisions/signoff.md, "A generated layout that fails LVS
  fails the build"). Its simulations
  (`name_<pdk>_postlayout_simulations`) and reports
  (`name_<pdk>_postlayout_report`) are built as `name_<pdk>`'s are, but
  that they read the cells that `name_<pdk>_layout` drew, for the
  layout's size and the extracted fingers' places, and judge every
  test, those that `name_<pdk>` leaves to it among them. It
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
* `name_block_under_test_files`: the `BlockUnderTest` files of its spec checks'
  pools (`RunnerPoolInfo.unspliced_block_under_test`) on each of its PDKs (pre-layout
  and, with a layout, post-layout; empty without a spec) and its effective
  children's `LedareBlockUnderTestFilesInfo`, for parents that simulate a child
  in a stated form. Test-only, manual, with the block's visibility.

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
* `name_<check>_tests`, for each check of `BLOCK_TEST_CHECKS`: a
  `test_suite` of every test of the package with the check's tag
  (`ledare_check_<check>`), its blocks' and variants', which
  `//blocks:<check>_tests` names of the block that each of its
  packages is named after.

It is a symbolic macro. Its attributes are typed and none is
configurable: Bazel refuses a value of another type, or a `select()`,
naming the attribute, before the macro runs, and a label reaches it
resolved in the calling package.

Every target states its visibility, which holds the calling package
(proposals/done/symbolic_block_macros.md, "Visibility"): `name`, and what other
packages may name of it beside it, the macro's `visibility`, which Bazel
gives with the calling package in it, the package's default where the BUILD
file states none; its tests, the package's default; and the rest, the
calling package alone, or what they state with it. As a symbolic macro's,
each is visible to //ledare's package too, where the macros are defined,
which names another block's targets by labels that it derives from a
child's or a variant's block's (`<child>_schematic`,
`<child>_schematic_circuits`, `<child>_cells`, `<child>_schematic_views`,
`<child>_block_under_test_files`, `<child>_<pdk>_child_baselines`,
`<child>_<pdk>_matching_evidence`, `<block>_schematic`,
`<block>_measurement_types`, `<block>_block_under_test_files`,
`<block>_<pdk>_child_baselines`, `<block>_<pdk>_matching_evidence`): a BUILD file that names
an alias as a child or as a variant's block declares an alias of each of
those beside it that grants `//ledare:__pkg__` its visibility
(docs/writing_a_block.md, "Blocks of blocks").
""",
    implementation = _ledare_block_impl,
    attrs = {
        "children": attr.string_keyed_label_dict(
            doc = """Dict from a field of the block's parameters message, a
message of another block's parameters, to the target of the block
that it places with them, its `name`, e.g. `{"comparator":
"//blocks/strongarm"}`: the block's children. The build fills in
each field, on each PDK, from the child's built parameters there
(`name_<pdk>_parameters`), so the block's parameter files don't
state it, and fail if they do; a block whose children's are all its
parameters names its PDKs in `processes`, and each child must have
parameters on each of them. The children are among the block's dependencies, so one that
is unfinished fails `name`, with its reason, and in
its LedareBlockInfo, and the children test (`name_<pdk>_children`)
checks that the schematic and the benches place other blocks'
modules only so. A block with a layout places its children's cells,
those that their own layout actions drew, which its layout action
reads (from each child's `name_<pdk>_gds`, through its `name_cells`,
which `name` depends on)
and never draws, so each child must have a layout too, or the
block's parameters fail to build, naming it. A field is one
message: a repeated field or a map can't be named by one target.""",
            configurable = False,
        ),
        "deps": attr.label_list(
            doc = """Further dependencies, e.g. the proto library of the block's
parameters, and other blocks whose code its own uses, by their
`name_schematic` (`_schematic_of`).""",
            configurable = False,
        ),
        "exceptions": attr.label(
            doc = """Label of the target's exceptions textproto file in the
package (e.g. `"inverter_exceptions.txtpb"`), a `ledare.Exceptions`
message (`ledare/exceptions.proto`) holding its `known_violation`,
`guideline_decline`, `unchecked`, `transient_figure`,
`estimate_decline` and `estimate_override` entries, where the target
alone reads it; or, where several targets read one file, the label
of the `ledare_exceptions` target that names them (e.g.
`":strongarm_shared_exceptions"`), told apart by the extension.
Checked and extracted per check and process by
`name_exceptions_extract` (`//ledare/exceptions:exceptions_extract`),
which every target has, of no file where it names none. See each PDK's
`ledare_pdk` check and estimate lists (`ledare/pdk/list.proto`) and
`ledare/exceptions/`.

An `estimate_decline` names one of Ledare's estimates of what a PDK
doesn't publish (in the PDK's compiled `PdkList`, as "estimated_resistor_mismatch") that
the target declines, with why, on the processes that it names, or
on each that has it: its checks hold it to none of the estimate, as
its spec checks' Monte Carlo samples leave a mismatch's units at
their nominal values, and its results say so, with the reason. An
`estimate_override` gives the target's own figure in its place, a
number above 0 in the estimate's unit, `value`, or of an estimate of
several figures a `figure` for each that it gives, by name, with
why: its spec checks' samples deal a mismatch by the target's
figure, and its results say so, with the reason. The extraction
fails on an estimate that a process lacks, a mismatch's in a target
without a spec, a finger's stress without a spec and a layout, a
check's figure without a layout but of a check that runs on a circuit
alone, one both declined and overridden
on a process, an override of a rule, which states no figure, or of a
figure that isn't above 0; and the tests fail where nothing in the
block rests on one, as the reports record it, or where an override
gives the estimate's own figure (proposals/done/estimates.md, "4.
How to override or opt out"). The simulations and the answers'
compiles read, per process, a file of the extraction of the names
and the figures of each kind that they read, without reasons, so
that an edit of a reason reruns none of them; the tests and tables
read the reasons from files of their own.""",
            configurable = False,
        ),
        "golden_spdx": attr.label(
            doc = """Optional label of a `golden_spdx_header` target whose
notice is written into the layout golden. Only with `layout_golden`.""",
            configurable = False,
        ),
        "interface_declarations": attr.string_keyed_label_dict(
            doc = """Optional map from PDK name to a binary `PhysicalInterface`
declaration proto (`.binpb`) that overrides the layout-authored `interface(...)`
for checked physical interface emission and publication on that PDK (used by
tests of publication validation).""",
            default = {},
            configurable = False,
        ),
        "layout": attr.label(
            doc = """The block's stick diagram, `<block>.stk` in this package, or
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
formulas and reads the script's parameters.""",
            configurable = False,
        ),
        "layout_edit": attr.label(
            doc = """For one of Ledare's fixtures alone, under //ledare/tests,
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
draw another layout.""",
            configurable = False,
        ),
        "layout_golden": attr.label(
            doc = """Optional golden file, a file of the package that exists (e.g.
`name_layout_golden.txtpb`, or in a subdirectory,
`golden/name_layout_golden.txtpb`), which pins the layout's hashes
with `name_layout_golden`: `touch` a new one, and
`bazel run :name_layout_golden -- --update` writes it.
Omit (`None`) to skip generating a layout golden test. Only with a
`layout`.""",
            configurable = False,
        ),
        "parameters_files": attr.string_keyed_label_dict(
            doc = """Dict from PDK name (e.g. "sky130A") to the textproto
with the block's parameters for that PDK, a file of the package or
one that a rule writes, as `ledare_values` (ledare/values.bzl) writes
one from a dict where values are shared or composed. The block's
PDKs are the keys of this and `processes`, each a key of `pdks`,
as are the keys of `requirements_files`; another fails when the BUILD
file loads. Each value is a file's label: a process without a file is
named in `processes`, as `None`, which the legacy macros took for one,
isn't a label.""",
            configurable = False,
        ),
        "parameters_message": attr.string(
            doc = """The full name of the block's parameters message,
e.g. "blocks.cdac.CdacParameters" (or `"ledare.NoParameters"`).""",
            configurable = False,
        ),
        "pdks": attr.string_keyed_label_dict(
            doc = """Dict from short PDK name (e.g. `"sky130A"`) to the
`ledare_pdk` target (returning `PdkInfo`) for that PDK, typically loaded
as `PDKS` from the project's `pdks.bzl`. Every key in `parameters_files`,
`processes` and `requirements_files` must be a key of `pdks`. Only the
targets for the block's own processes are added as dependencies, so
listing unused PDKs in a shared `PDKS` table does not fetch them.""",
            mandatory = True,
            configurable = False,
        ),
        "pex": attr.string(
            doc = """How much of its extracted wiring the simulations of its
spec check after layout have: `"full"`, the default, the whole extraction;
`"reduced"`, smaller passive circuits in place of parts of the wiring, which
keep the contacts that matching depends on; or `"aggressively_reduced"`,
coarser ones, which can move those too. Every device stays, each finger with
its own parameters, and every loop break finds the wire that it cuts whole.
Both reductions are approximations: the report says which it had, and how much
smaller it was. A small block keeps its full extraction where it isn't worth
reducing. It changes nothing else: LVS, DRC, the symmetry check and
`layout()`'s figures read the full extraction, and the sign-off checks'
simulations have the schematic, with no wiring. Without a layout there is none,
`"none"`.
A variant doesn't take its block's.""",
            configurable = False,
        ),
        "processes": attr.string_list(
            doc = """The PDKs on which the block has no parameters file, as a
parent whose parameters are all its children's (`children`); not
one that `parameters_files` names.""",
            configurable = False,
        ),
        "requirements_files": attr.string_keyed_label_dict(
            doc = """Dict from PDK name to the textproto with what the
block's use requires on that PDK, the conditions and limits that its
spec reads as `self.requirements`: a message of the type that the
spec declares (`Spec[InverterParameters, InverterRequirements]`), a
file of the package or one that a rule writes, as
`parameters_files`. Its keys are the block's PDKs. A field that the
message doesn't have, a required one that the file leaves out, or a
unit without its value, fails the build, naming the block and the
PDK. It is empty (the default) for a block whose spec declares
`NoRequirements`, which requires nothing, as Ledare's fixtures'
specs do. Each value is a file's label, as `None`, which the legacy
macros took for a process whose requirements state nothing, isn't
one: once it names one process it names each of the block's, so such
a process has an empty textproto, where the message has no required
field, and a block whose every process was `None` has no
`requirements_files` (docs/writing_a_block.md, "BUILD").""",
            configurable = False,
        ),
        "schematic": attr.label(
            doc = """The block's schematic file, a file of this package or one of another
package's that is visible to it, told by its extension: a drawn schematic,
`<block>.schi`, which a Rust front end reads
(docs/schematic_format.md), or a script, `<block>.schi.star`, which a
Rust host evaluates (docs/schematic_scripts.md), in a build action
with no Python of the block's; a bare `.star` is refused, as a script
names its dialect. `name` writes the block's generator file of it,
`name_generator.binpb`, for the Python that builds its schematic,
which reads it with ledare/block.py (`name_description`); a block
of the package that names the same file has its own, of which the
loader makes the one generator of the two. Its `children` are what
the file's `child()` reads.""",
            configurable = False,
        ),
        "shard_count": attr.int(
            doc = """Shards of each spec check (default 1), each a build
action on one CPU, with no deadline of its own (a command's outer
timeout stops one that hangs; decisions/netlists_and_simulation.md,
"A simulation pool's actions and a spec check's report actions have
no deadline of their own"), among
which the methods at their conditions are dealt.""",
            default = 1,
            configurable = False,
        ),
        "simulation_stages": attr.int(
            doc = """The spec checks' pools' most result-dependent
simulation stages, a positive int, 1 by default, each stage planned
in one action, a target of its own, which the macro declares by it.
Solver sessions are deduplicated before check sharding and shared by
their requests' content across pools, stages and blocks; every solve
uses one CPU. A variant of a block whose count isn't 1 states it too.""",
            default = 1,
            configurable = False,
        ),
        "size": attr.string(
            doc = """Size of the layout's golden test (default small), when
`layout_golden` is set; it reads the layout that its layout action
drew rather than drawing it. The block's other tests, such as its
children and purity tests, stay small, and so do its spec tests
and its layout's checks, which only read their reports, whose
actions have no deadline of their own. A variant (`ledare_variant`)
doesn't inherit it.""",
            default = "small",
            values = ["small", "medium", "large", "enormous"],
            configurable = False,
        ),
        "srcs": attr.label_list(
            doc = """The block's own Python helper files, if any; none, the default,
for a block with no Python of its own. Each file is in one block's
`srcs`.""",
            configurable = False,
        ),
        "subcell_depth": attr.int(
            doc = """The levels of subcells that the block's stick diagram
or procedural layout may nest (stick_format.md and
procedural_layouts.md, "Subcells"), each a `def` of the diagram
that a row of cells calls, or a function of the script's top level
that a row of cells places: 1, the default, where a subcell calls
none, 2 where one does, and so on: a subcell of level k + 1 is one
that a subcell of level k calls. The build declares the chains of
that many levels on each process, a variant's as its block's, which
shares it, and the front end or the host's plan refuses a call
deeper, naming the depth that it needs. A depth other than the
default, 1, needs a stick diagram's or a procedural layout's
`layout`, as only those have subcells.""",
            default = 1,
            configurable = False,
        ),
        "unfinished": attr.string_list(
            doc = """Processes on which the target's `exceptions` file lists a
shortfall that a foundry or its use rejects (`drc`, a hazard that a
deck answers, `tap_distance`, `device_sizes` or `postlayout`),
marking the target unfinished there so `name` and `name_<pdk>_gds`
fail to build; held equal to the file's entries by
`name_exceptions_extract`.
Only with `exceptions`.""",
            configurable = False,
        ),
        "unsimulated": attr.string_dict(
            doc = """Dict from a kind of simulation that the block's spec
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
Carlo samples ...").""",
            configurable = False,
        ),
        "verification": attr.label(
            doc = """The label of the block's verification, a
`ledare_verification`, its bench and the spec that its measurements
are held to (docs/bench_format.md), whose checks the runner plans
and reports (ledare/spec/runner), and which every program that reads
the spec imports as a spec's class (its `name_data_spec` and
`name_hooks_spec`); its `parameters_message` must be the block's,
or `name` fails to build. Blocks that share a bench and a spec name
one. None for a block without one, as work before a spec: it then
has the checks that need no spec, not the spec checks, before or
after layout, requirements or a sweep; and `name` fails to build,
saying so, so that nothing uses a block that nothing can judge, as
for an unfinished block.""",
            configurable = False,
        ),
    },
)

# Private test-only macro running `ledare_block`'s full implementation with its
# layout targets and generated tests tagged `manual`, so expected-failure
# physical interface fixtures can test `LedarePhysicalInterfaceValidate` refusal
# and inspect failed reports without failing wildcard `//...`.
_manual_block = macro(
    doc = """`ledare_block`'s implementation with its layout targets and
generated tests tagged `manual`, for expected-failure fixtures.""",
    implementation = _ledare_block_impl,
    inherit_attrs = ledare_block,
    attrs = {
        "manual_tests": attr.bool(
            default = True,
            configurable = False,
        ),
    },
)

# The implementation of `ledare_variant`, whose `doc` says what it makes,
# and of `_sweep_variant`, a sweep's variant, which `ledare_sweep` alone
# makes, given its own label as `sweep`.
def _ledare_variant_impl(
        name,
        visibility,
        block,
        parameters_files,
        requirements_files,
        processes,
        layout,
        exceptions,
        unfinished,
        unsimulated,
        size,
        shard_count,
        simulation_stages,
        layout_golden,
        golden_spdx,
        verification,
        children,
        clear,
        inherit_estimates,
        pex,
        interface_declarations = None,
        child_forms = None,
        sweep = "",
        estimates = None,
        stages_argument = "",
        tests = None,
        undrawable = False,
        manual_all = False,
        manual_tests = False,
        **kwargs):
    # A macro that inherits attributes takes the others as `kwargs`, of
    # which `_sweep_variant` has none (it states every one of
    # `ledare_variant`'s). `sweep`, `estimates`, `stages_argument`, `tests`,
    # `undrawable`, `manual_all`, and `manual_tests` are private macros' alone.
    if kwargs:
        fail("%s: no variant takes %s" % (name, ", ".join(sorted(kwargs))))

    # Nor a variant's, a sweep's among them, as a block's.
    problem = library_name_problem(name)
    if problem:
        fail(problem)

    # The variant's own label, of the calling package, as the block's.
    here = native.package_relative_label(name)

    # A sweep's variant's every target is `testonly`, so that Bazel refuses
    # it to every target that isn't, a block's and a variant's that no sweep
    # made among them, through any attribute, at any depth: `sweep`, which
    # `_sweep_variant` alone sets (decisions/blocks.md, "A sweep's targets
    # are `testonly`, ..."). Another variant's are as its package's default,
    # unset (None), as a block's are.
    testonly = True if sweep else None
    target_tags = ["manual"] if manual_all else []
    simulation_stages = 0 if simulation_stages == None else simulation_stages
    if simulation_stages < 0:
        fail("simulation_stages: %s's simulation_stages is %d, not a positive int, or 0, the default, for its block's" % (name, simulation_stages))

    # `_sweep_variant` and `_manual_variant`, which inherit these, have None
    # for each omitted attribute. Default only `None` so explicit invalid
    # values such as `shard_count = 0` are still rejected downstream.
    layout = True if layout == None else layout
    parameters_files = {} if parameters_files == None else parameters_files
    requirements_files = {} if requirements_files == None else requirements_files
    processes = [] if processes == None else processes
    unfinished = [] if unfinished == None else unfinished
    unsimulated = {} if unsimulated == None else unsimulated
    size = "small" if size == None else size
    shard_count = 1 if shard_count == None else shard_count
    inherit_estimates = False if inherit_estimates == None else inherit_estimates
    interface_declarations = {} if interface_declarations == None else interface_declarations
    children = {} if children == None else children
    clear = [] if clear == None else clear
    for path in clear:
        if not path or [found for found in path.split(".") if not found]:
            fail("clear: %s clears %s, which isn't a path of field names joined by `.`, as \"tail.w\"" % (name, json.encode(path)))
    if len(clear) != len({path: None for path in clear}):
        fail("clear: %s clears a field twice: %s" % (name, ", ".join(clear)))
    if inherit_estimates and exceptions != None:
        fail("inherit_estimates: %s inherits what its block takes of Ledare's estimates, so it names no exceptions file of its own, whose declines and overrides the inherited would hide" % name)
    if estimates and not inherit_estimates:
        fail("%s: a sweep's estimates are over its block's, which its variant inherits" % name)
    of_processes = processes_of(name, {
        "parameters_files": parameters_files,
        "processes": processes,
        "requirements_files": requirements_files,
    }, variant = True)
    if of_processes.problem:
        fail(of_processes.problem)
    processes = of_processes.processes
    _check_exceptions(name, processes, exceptions, unfinished, here)
    exceptions_text = _exceptions_text(exceptions, here)
    check_unsimulated(name, unsimulated)
    golden_problem = layout_golden_problem(name, layout, layout_golden, golden_spdx, here, variant = True)
    if golden_problem:
        fail(golden_problem)
    if interface_declarations:
        if not layout:
            fail("interface_declarations: %s has no layout" % name)
        unknown = [p for p in interface_declarations if p not in processes]
        if unknown:
            fail("interface_declarations: %s lists processes %r not in %r" % (name, unknown, processes))
    problem = pex_problem(name, layout, pex)
    if problem:
        fail(problem)
    forms_problem = child_forms_problem(name, layout, child_forms)
    if forms_problem:
        fail(forms_problem)
    child_forms_stated = child_forms != None
    forms = dict(child_forms) if child_forms else {}
    package = native.package_name()

    # Its `visibility`, with the calling package in it, as a block's.
    library, library_visibility = _library(
        name,
        package,
        visibility,
        unsimulated = unsimulated,
        unfinished = unfinished,
        exceptions = exceptions_text,
        testonly = testonly,
        processes = [] if manual_all else processes,
    )
    exceptions_extract = _facts_and_extraction(
        name,
        processes,
        layout,
        True,
        unfinished,
        exceptions,
        base_facts = block.same_package_label(block.name + "_facts"),
        testonly = testonly,
        tags = target_tags,
    )

    # Its parameters and requirements on each process, over its block's,
    # which its checks read, and its tests and binaries through
    # `name_parameters`.
    built = {"parameters": {}, "requirements": {}}
    raw_parameters_files = dict(parameters_files)
    raw_requirements_files = dict(requirements_files)
    for pdk in processes:
        source = "//%s:%s on %s" % (package, name, pdk)
        param_file_bin = None
        if pdk in raw_parameters_files:
            param_file_bin = name + "_" + pdk + "_parameters_file_binary"
            bin_extra = {}
            if sweep:
                bin_extra["sweep"] = sweep
            if child_forms_stated:
                bin_extra["child_forms_stated"] = True
            _block_proto_binary(
                name = param_file_bin,
                testonly = testonly,
                allow_extensions = True,
                allow_partial = True,
                block = block,
                kind = "parameters",
                layoutless = not layout,
                out = name + "_" + pdk + "_parameters_file.binpb",
                pdk = pdk,
                source = source,
                src = raw_parameters_files[pdk],
                tags = target_tags,
                visibility = library_visibility,
                **bin_extra
            )
            param_file_bin = ":" + param_file_bin
        target = name + "_" + pdk + "_parameters"

        # A sweep's, with the sweep's label, by a rule of its own, which
        # alone has `sweep` (`_sweep_parameters`), so that they may set any
        # field and place the sweep's own child variants.
        param_extra = {}
        if sweep:
            param_extra["sweep"] = sweep
        if child_forms_stated:
            param_extra["child_forms_stated"] = True
            if forms:
                param_extra["child_forms"] = forms
        (_sweep_parameters if sweep else _block_parameters)(
            name = target,
            testonly = testonly,
            out = target + ".binpb",
            block = block,
            children = children,
            clear = clear,
            pdk = pdk,
            file_binary = param_file_bin,
            layoutless = not layout,
            source = source,
            tags = target_tags,
            visibility = _package_default(),
            **param_extra
        )
        built["parameters"][pdk] = ":" + target

        req_file_bin = None
        if pdk in raw_requirements_files:
            req_file_bin = name + "_" + pdk + "_requirements_file_binary"
            req_bin_extra = {}
            if sweep:
                req_bin_extra["sweep"] = sweep
            if child_forms_stated:
                req_bin_extra["child_forms_stated"] = True
            _block_proto_binary(
                name = req_file_bin,
                testonly = testonly,
                allow_extensions = True,
                allow_partial = True,
                block = block,
                kind = "requirements",
                layoutless = not layout,
                out = name + "_" + pdk + "_requirements_file.binpb",
                pdk = pdk,
                source = source,
                src = raw_requirements_files[pdk],
                tags = target_tags,
                visibility = library_visibility,
                **req_bin_extra
            )
            req_file_bin = ":" + req_file_bin
        target = name + "_" + pdk + "_requirements"
        req_extra = {}
        if sweep:
            req_extra["sweep"] = sweep
        if child_forms_stated:
            req_extra["child_forms_stated"] = True
        _block_requirements(
            name = target,
            testonly = testonly,
            out = target + ".binpb",
            block = block,
            pdk = pdk,
            file_binary = req_file_bin,
            layoutless = not layout,
            source = source,
            tags = target_tags,
            visibility = _package_default(),
            **req_extra
        )
        built["requirements"][pdk] = ":" + target

    # The variant: its block's code, and what its checks are built from; a
    # sweep's, with the sweep's label, by a rule of its own, which alone has
    # `sweep` (`_sweep_block`).
    # Its own children in place of some of its block's, with their cells,
    # circuits and view inputs, as a parent's are given.
    block_extra = {}
    if sweep:
        block_extra["estimates"] = estimates
        block_extra["stages_argument"] = stages_argument
        block_extra["sweep"] = sweep
    if child_forms_stated:
        block_extra["child_forms_stated"] = True
        if forms:
            block_extra["child_forms"] = forms
    if interface_declarations:
        block_extra["interface_declarations"] = interface_declarations
    (_sweep_block if sweep else _block)(
        name = library,
        testonly = testonly,
        deps = [block],
        block = "//%s:%s" % (package, name),
        children = children,
        children_cells = _children_cells(children) if layout else [],
        children_circuits = _children_circuits(children),
        children_views = _children_views(children),
        layoutless = not layout,
        processes = processes,
        parameters_files = built["parameters"],
        requirements_files = built["requirements"],
        exceptions = exceptions_extract,
        facts = ":" + name + "_facts",
        inherit_estimates = inherit_estimates,
        pex = pex_of(layout, pex),
        unsimulated = unsimulated,
        stages = simulation_stages,
        verification = verification,
        tags = target_tags,
        visibility = library_visibility,
        **block_extra
    )
    _schematic(
        name = library + "_schematic",
        testonly = testonly,
        block = ":" + library,
        deps = [_schematic_of(block)],
        tags = target_tags,
        visibility = library_visibility,
    )

    # Its block's measurement types, for a variant of it, or its own
    # verification's.
    if verification:
        _verification_measurement_types(
            name = name + "_measurement_types",
            testonly = testonly,
            verification = verification,
            tags = target_tags,
            visibility = visibility,
        )
    else:
        py_library(
            name = name + "_measurement_types",
            testonly = testonly,
            deps = [_measurement_types_of(block)],
            tags = target_tags,
            visibility = visibility,
        )

    if manual_all:
        for pdk in processes:
            _schematic_circuit(
                name = name + "_" + pdk + "_schematic_circuit",
                testonly = testonly,
                bindings = name + "_" + pdk + "_bindings.binpb",
                block = ":" + library,
                pdk = pdk,
                circuit = name + "_" + pdk + "_schematic_circuit.binpb",
                images = name + "_" + pdk + "_net_images.binpb",
                parameters_binary = ":" + name + "_" + pdk + "_parameters",
                tags = target_tags,
                visibility = _package_default(),
            )
        _block_circuits(
            name = name + "_schematic_circuits",
            testonly = testonly,
            block = ":" + library,
            circuits = [":%s_%s_schematic_circuit" % (name, pdk) for pdk in processes],
            tags = target_tags,
            visibility = visibility,
        )
        _block_schematic_views(
            name = name + "_schematic_views",
            testonly = testonly,
            block = ":" + library,
            circuits = [":%s_%s_schematic_circuit" % (name, pdk) for pdk in processes],
            tags = target_tags,
            visibility = visibility,
        )
        return

    # Every check of its block, as a block's are made.
    _block_checks(
        name = name,
        block = ":" + library,
        processes = processes,
        layout = layout,
        golden = layout_golden,
        golden_spdx = golden_spdx,
        size = size,
        shard_count = shard_count,
        unfinished = unfinished,
        exceptions = exceptions_text,
        visibility = library_visibility,
        cells_visibility = visibility,
        unsimulated = unsimulated,
        raw_parameters_files = raw_parameters_files,
        raw_requirements_files = raw_requirements_files,
        manual = bool(sweep) or manual_tests,
        testonly = testonly,
        # The number of its block's stages that it states, by which its
        # pools' rounds are declared, or Ledare's default where it states
        # none, which its `_block` holds to its block's (`_stated_stages`).
        stages = simulation_stages or DEFAULT_STAGES,
        tests = tests or [],
        swept = bool(sweep),
        undrawable = bool(undrawable),
        base = block,
        children = children,
        child_forms = forms,
        interface_declarations = interface_declarations,
        pex = pex_of(layout, pex),
    )

def _variant_child_forms_impl(name, visibility, child_forms):
    _ = visibility
    _ = child_forms
    fail("%s: _variant_child_forms is a private attribute carrier for ledare_variant" % name)

# Private attribute carrier so `ledare_variant` receives `child_forms = None`
# when omitted and `child_forms = {}` when explicitly stated as `{}` (Bazel
# symbolic macros default direct `attr.string_dict()` to `{}`, whereas
# `inherit_attrs` passes `None` when omitted).
_variant_child_forms = macro(
    doc = "Private attribute carrier for ledare_variant's child_forms.",
    implementation = _variant_child_forms_impl,
    attrs = {
        "child_forms": attr.string_dict(
            doc = """Optional dict from a field of the block's children to the
form in which this variant simulates it (`"extracted"`, or `"schematic"` for a
child that carries forms; `"reduced"` is reserved and refused until
implemented). Only valid on a variant with `layout = False`. Not inherited: a
variant of a target that carries forms must state `child_forms` explicitly
(each field again, or `child_forms = {}` for none).""",
            configurable = False,
        ),
    },
)

ledare_variant = macro(
    doc = """A declared parameter set of a block, and every check of the block at it.

A variant is the block at other parameters, or for a use with other
requirements: the buffer's second stage, three times the inverter, is
`ledare_variant(name = "inverter_x3", block = "//blocks/inverter",
...)` in the buffer's package. It has the block's code, schematic,
spec and layout, if the block has one, which it reads from
the block's LedareBlockInfo, and parameters and requirements of its
own, files, which merge over the block's on each process: the block's
built file first, then the variant's file, by the fields that it sets.
A dict that a BUILD file composes reaches it as a file that
`ledare_values` writes (ledare/values.bzl), an overlay of the fields
that the dict and its own file set. In the package of the block
whose parameters message it is (its `owner`, also for a variant of a
variant), a variant may set any parameter; elsewhere, only the fields
that the block exposes, `[(ledare.variant) = true]` on the fields of
its parameters message, which the build checks, of a file and of what
`ledare_values` states. It may change any requirement, and set none of
the fields that the block's children fill in, which the build fills in
from its children: the block's, with any that its `children` puts in
place of one, which is how a variant gets another child.

Its targets are its block's, with the same names, made from the
variant's `name` as `ledare_block` makes a block's from its own
(`name`, `name_<pdk>`, `name_<pdk>_parameters`,
`name_<pdk>_parameters_binary`, `name_<pdk>_parameters_file_binary`,
`name_<pdk>_schematic_circuit`, `name_<pdk>_requirements`,
`name_<pdk>_requirements_binary`, `name_<pdk>_requirements_file_binary`,
`name_description`, `name_block_under_test_files`, `name_<pdk>_child_baselines`,
`name_<pdk>_matching_index`, `name_<pdk>_matching_evidence`,
`name_<pdk>_signoff_tree`, `name_<pdk>_children`,
`name_signoff_table`, `name_<pdk>_signoff_data`, `name_<pdk>_signoff_view`,
`name_<pdk>_info_view` and
`name_qualification_table`, which render its tables and interactive views,
with `name_measurement_types`, its block's, and
with a layout, the layout's and its
checks, the spec after layout, `name_<pdk>_gds` and, when
`layout_golden` is set, `name_layout_golden`, or without one the
circuit-only sign-off, `name_<pdk>_circuit_signoff`; see `ledare_block`), but
none of a block's code: no `name_code`, binaries or purity test. Which they
are is chosen when BUILD files load, and a variant's can't read its block's,
so a variant states whether it has a layout (`layout`): a variant of a block
without a layout states `layout = False`, which a variant of a block with one
may state too, as a model of the block at other sizes that nothing draws. Its
parameters and requirements, which every target of it reads, fail to build,
naming the block and the fix, where a variant with a layout is of a block
without one. So removing a layout from a block breaks each variant of it that
doesn't state `layout = False`, in every package, until it does.

* `name` is a rule that forwards the block's target, so that what
  depends on the variant imports the block's code, and returns
  LedareBlockInfo, with the block's code's entry points and binaries,
  its children, and the variant's own files and listings. If the
  variant is unfinished, listing on any PDK a shortfall that marks it
  so (see `ledare_block`'s `exceptions` and `unfinished`), or leaving its
  spec's Monte Carlo or gradients unsimulated (`unsimulated`), `name`
  instead fails to build, giving the reason, and the variant is
  `name_library`, which only its own package, scratch code and
  framework_tests can use; as a block's, its `name` doesn't end in
  `_library`.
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
  files (`name_<pdk>_parameters_binary` and
  `name_<pdk>_requirements_binary` alias them); and
  `name_<pdk>_schematic_circuit` by its schematic file's front end and
  finish actions, from the variant's parameters.

It is a symbolic macro, as `ledare_block` is: its attributes are typed and
none is configurable, and every target states its visibility, as a
block's do (`visibility` of `name`, the variant, and of what other
packages may name of it beside it, the package's default where the BUILD
file states none).
""",
    implementation = _ledare_variant_impl,
    inherit_attrs = _variant_child_forms,
    attrs = {
        "block": attr.label(
            doc = """The block's target, its `name`, e.g. "//blocks/inverter".""",
            mandatory = True,
            configurable = False,
        ),
        "children": attr.string_keyed_label_dict(
            doc = """Dict from a field of the block's children to the
variant's own child there, in place of the block's: a block's or a
variant's `name` of the same code as the block's child, its generator,
which is the block's child at other parameters, as a `ledare_variant` of
it, e.g. `{"second": ":inverter_x4"}`. The build fills that field of the
variant's parameters in from it, its layout places its cell, and its
checks read it, as a parent's do its children; the block's other children
stay. Each must have a spec, and a layout where the block has one.""",
            configurable = False,
        ),
        "clear": attr.string_list(
            doc = """Fields of the block's parameters that the variant's
merge clears before its files merge over them, each a path of field names
joined by `.`, `"wire_width"`, `"tail.fingers"`: unset, or for a repeated
field or a map, emptied, which a file can't say, a singular field too
(`//ledare/params:merge_parameters`). A quantity is cleared whole: `clear`
names it, never its value or its unit. Outside the package of the block
whose parameters message it is, only a path of a field that the block
exposes, as for what it sets; never a field that a child fills in, nor a
required one, which the merge would find unset.""",
            configurable = False,
        ),
        "exceptions": attr.label(
            doc = """As `ledare_block`'s, for the variant; where it shares its
block's file, a `ledare_exceptions` target that names both, and the
file names both targets. What it takes of Ledare's estimates is its
own, never its block's, as the reason is about the variant's sizes
and use: an `estimate_decline` or `estimate_override` scoped to the
block alone (`target:`) doesn't reach it.""",
            configurable = False,
        ),
        "golden_spdx": attr.label(
            doc = """Optional label of a `golden_spdx_header` target whose
notice is written into this variant's layout golden. Only with
`layout_golden`.""",
            configurable = False,
        ),
        "inherit_estimates": attr.bool(
            doc = """Whether the variant takes what its block takes of
Ledare's estimates, each decline and override with its reason, and its
block's own figures for its devices' transients, in place of its own: the
block's extraction's files of them, from its target, on the variant's
processes. False, the default, for its own, as a reason is about the
block's sizes and use. With it, the variant names no `exceptions` of its
own, whose declines and overrides the block's would hide; a sweep's
variants inherit their block's so.""",
            configurable = False,
        ),
        "interface_declarations": attr.string_keyed_label_dict(
            doc = """Optional dict from PDK name to a binary `PhysicalInterface`
declarations file (`.binpb`) overriding the base block's declarations on those
processes. Laid-out variants automatically inherit their base block's
`interface_declarations` on any process not overridden here.""",
            allow_files = [".binpb"],
            configurable = False,
        ),
        "layout": attr.bool(
            doc = """Whether the variant has a layout: True, the default, for
one that draws its block's layout and checks it, as the block does, which
its block must have; False for one without, of a block with a layout or
without, which has a target's checks without a layout, as a block without
one has: the checks before layout, its spec's check among them, which leaves
each test that needs the drawn layout Unchecked, and the circuit-only
sign-off of its circuit from its schematic. Its LedareBlockInfo then has no
layout, so a parent with a layout refuses it as a child, as it refuses a
block without one, and a parent without one places it: a model of a
laid-out block at the sizes that its extraction gives, for a parent that is
still a schematic. It takes no `layout_golden`, nor a listing of a check
that reads a layout's cells.""",
            default = True,
            configurable = False,
        ),
        "layout_golden": attr.label(
            doc = """Optional golden file, a file of the package that exists (e.g.
`name_layout_golden.txtpb`, or in a subdirectory,
`golden/name_layout_golden.txtpb`), which pins the layout's hashes
with `name_layout_golden`: `touch` a new one, and
`bazel run :name_layout_golden -- --update` writes it.
Omit (`None`) to skip generating a layout golden test. Not with
`layout = False`.""",
            configurable = False,
        ),
        "parameters_files": attr.string_keyed_label_dict(
            doc = """Dict from PDK name to a textproto that the
variant's parameters merge over the block's there, as a sweep's
variant merges (a scalar or a repeated field that it sets replaces
the block's, and a message merges field by field), so that its
`pins: []` sets nothing and leaves the block's values: a file of
the package, or one that `ledare_values` writes from a dict, given
the block and `kind = "parameters"`. The variant's processes are
the keys of this, `requirements_files` and `processes`, each one
of the block's. Each value is a file's label: where `None` stated a
process on which the variant keeps its block's values, drop the `None`
entries of both dicts, then name in `processes`, once, each process that
neither dict names any more; one that a remaining file names is the
variant's already, which `processes` mustn't repeat
(docs/writing_a_block.md, "BUILD").""",
            configurable = False,
        ),
        "pex": attr.string(
            doc = """How much of its extracted wiring the simulations of its
spec check after layout have: `"full"`, the default, the whole extraction;
`"reduced"`, smaller passive circuits in place of parts of the wiring, which
keep the contacts that matching depends on; or `"aggressively_reduced"`,
coarser ones, which can move those too. Every device stays, each finger with
its own parameters, and every loop break finds the wire that it cuts whole.
Both reductions are approximations: the report says which it had, and how much
smaller it was. A small block keeps its full extraction where it isn't worth
reducing. It changes nothing else: LVS, DRC, the symmetry check and
`layout()`'s figures read the full extraction, and the sign-off checks'
simulations have the schematic, with no wiring. Without a layout there is none,
`"none"`.
The variant states its own: its block's `pex` isn't its default.""",
            configurable = False,
        ),
        "processes": attr.string_list(
            doc = """The PDKs on which the variant keeps its block's
parameters and requirements as they are, with no file; not one
that `parameters_files` or `requirements_files` names.""",
            configurable = False,
        ),
        "requirements_files": attr.string_keyed_label_dict(
            doc = """Dict from PDK name to a textproto that merges
over the block's requirements there, as `parameters_files` over its
parameters, or one that `ledare_values` writes, given
`kind = "requirements"`. Each value is a file's label, as
`parameters_files`', with which the same holds the other way.""",
            configurable = False,
        ),
        "shard_count": attr.int(
            doc = """Shards of each spec check (default 1), as
`ledare_block`'s `shard_count` says.""",
            default = 1,
            configurable = False,
        ),
        "simulation_stages": attr.int(
            doc = """The number of its block's simulation stages,
`ledare_block`'s `simulation_stages`, which a variant states where it
isn't Ledare's default, 1, since its pools' rounds are declared by it
when BUILD files load, where its block's can't be read; or 0, the default, which states none, for a block of 1. Its
analysis fails where the count differs from its block's, naming the
block's: a variant's schedule is its block's.""",
            configurable = False,
        ),
        "size": attr.string(
            doc = """Size of the variant's layout's golden test (default small), when
`layout_golden` is set, as `ledare_block`'s `size` says. It isn't
inherited from the block: a variant of a block that needs another
states it too.""",
            default = "small",
            values = ["small", "medium", "large", "enormous"],
            configurable = False,
        ),
        "unfinished": attr.string_list(
            doc = """As `ledare_block`'s, for the variant: processes on which
its `exceptions` file lists what marks it unfinished. Only with
`exceptions`.""",
            configurable = False,
        ),
        "unsimulated": attr.string_dict(
            doc = """As `ledare_block`'s, for the variant: not the block's,
as each target chooses what its checks leave out.""",
            configurable = False,
        ),
        "verification": attr.label(
            doc = """A `ledare_verification` whose bench and spec the
variant's checks run in place of its block's, e.g. a spec of some of the
block's tests: of the block's parameters message, and of its requirements
message, as the variant's requirements merge over the block's. None, the
default, for the block's.""",
            configurable = False,
        ),
    },
)

# Private test-only macro running `ledare_variant`'s exact implementation with
# every declared target tagged `manual`, so analysis tests (`fails_to_build_test`)
# can exercise the real variant dependency graph without breaking wildcard builds.
_manual_variant = macro(
    doc = """`ledare_variant`'s implementation with every declared target tagged
`manual`, for analysis tests of refusing variants.""",
    implementation = _ledare_variant_impl,
    inherit_attrs = ledare_variant,
    attrs = {
        "manual_all": attr.bool(
            default = True,
            configurable = False,
        ),
    },
)

# Private test-only macro running `ledare_variant`'s full pipeline (including
# layouts, reports, child baselines, and signoff/tree arguments) with its
# generated tests tagged `manual`, so expected-failure sign-off fixtures can
# invoke `//ledare/signoff/judge` directly without failing wildcard `//...`.
_manual_tests_variant = macro(
    doc = """`ledare_variant`'s full implementation with generated tests tagged
`manual`, for expected-failure sign-off fixtures.""",
    implementation = _ledare_variant_impl,
    inherit_attrs = ledare_variant,
    attrs = {
        "manual_tests": attr.bool(
            default = True,
            configurable = False,
        ),
    },
)

# A variant that a sweep made: `ledare_variant`'s implementation, given the
# label of the `ledare_sweep` that makes it, `sweep`. Private to ledare.bzl, so
# that `ledare_sweep` alone makes a variant a sweep's, with its own label
# (decisions/blocks.md, "A sweep's targets are `testonly`, ..."), which every
# target of it then is (`ledare_variant`'s implementation, `testonly`). It
# inherits `ledare_variant`'s attributes, whose defaults are then None, so
# `ledare_sweep` states each.
_sweep_variant = macro(
    doc = """A variant that a sweep made, as `ledare_variant` makes one, whose
`name` carries the sweep's label in its LedareBlockInfo (`_sweep_block`) and
whose tests are tagged `manual`; it declares no suite of a check.""",
    implementation = _ledare_variant_impl,
    inherit_attrs = ledare_variant,
    attrs = {
        "estimates": attr.label(
            doc = "The sweep's own declines and overrides of Ledare's estimates over its block's (`_sweep_estimates`), which the variant inherits, or None.",
            configurable = False,
        ),
        "stages_argument": attr.string(
            doc = """How the sweep states the number of the variant's block's
stages, with `%d` for it, which the variant's analysis names where the count
is wrong (`_stated_stages`): `simulation_stages = %d` of the swept block's,
`child_simulation_stages = {"<field>": "%d"}` of a child's.""",
            configurable = False,
        ),
        "sweep": attr.string(
            doc = "The label of the `ledare_sweep` that makes the variant, as `str` of a Label gives it.",
            mandatory = True,
            configurable = False,
        ),
        "tests": attr.string_list(
            doc = """The tests of its block's spec that its spec checks plan and
report alone, each as a report names it, `test_<name>`, or none for every
test: the sweep's `tests`, of a variant of the swept block.""",
            configurable = False,
        ),
        "undrawable": attr.bool(
            doc = """Whether the variant's layout can't be drawn, so that the
simulation pools that read it carry `no-pool-gate`, which `pool_gate` skips:
of a test's sweep (`rules_for_tests.sweep`'s `undrawable`; `_block_checks`'
`undrawable`). False of every `ledare_sweep`'s. Every sweep's variant's targets
that draw its layout or read its reports are `manual` whatever it says
(`_block_checks`' `swept`).""",
            configurable = False,
        ),
    },
)

# The characters of a name that a sweep's variant may have, which a target's
# name may, and the sweep's manifest and its table's columns read whole.
_SWEEP_NAME_CHARACTERS = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-."

def _named(name):
    """Whether `name` may name a sweep's variant.

    It may where it isn't empty and is of `_SWEEP_NAME_CHARACTERS` alone.
    """
    return bool(name) and not [character for character in name.elems() if character not in _SWEEP_NAME_CHARACTERS]

def _grid_text(value):
    """A number, a bool or a string in a variant's name.

    `.` as `p`, `-` as `m`, in lowercase, so that `1.5` is `1p5` and `-2`
    `m2`.
    """
    return ("%s" % value).replace(".", "p").replace("-", "m").lower()

def _grid_leaf(value):
    """A scalar's or a quantity's part of a variant's name, or None.

    A quantity, a dict of one unit and its number, is its number and its
    unit, so that `{"um": 1.5}` is `1p5um` and `{"nm": 1}` `1nm`, and two
    values in two units name two variants; a number, a bool or a string is
    itself (`_grid_text`).
    """
    if type(value) == "dict":
        if len(value) == 1:
            unit, number = value.items()[0]
            if type(number) in ("int", "float"):
                return _grid_text(number) + unit.lower()
        return None
    if type(value) in ("int", "float", "bool", "string"):
        return _grid_text(value)
    return None

def _grid_part(value):
    """A value's part of a variant's name, or None.

    A scalar or a quantity as `_grid_leaf` names it, a message as each of its
    fields' names and values in their names' order, `fingers8_w16um`; None
    for a message within a message.
    """
    found = _grid_leaf(value)
    if found != None or type(value) != "dict":
        return found
    parts = []
    for key in sorted(value):
        leaf = _grid_leaf(value[key])
        if leaf == None:
            return None
        parts.append(key + leaf)
    return "_".join(parts)

def grid_variants(axes):
    """Every combination of `axes`' values, as `grid` gives it, or why not.

    A function of its arguments alone, which `grid` calls, so that a test
    holds what it names and refuses (framework_tests/private/sweeps).

    Args:
      axes: Dict from a field of the block's parameters to a list of its
        values, each as a variant's dict states it.

    Returns:
      A struct of `variants`, a dict from each variant's name, its fields'
      names and values in the fields' order (`wn1p2um_wp3p0um`), to its
      fields, as `json.encode` gives them, as `ledare_sweep`'s `variants`
      takes them; and `problem`, why `axes` can't name its variants, or
      None.
    """
    if not axes:
        return struct(variants = {}, problem = "grid: give a field and its values, as `grid(wn = [{\"um\": 1.0}, {\"um\": 1.2}])`")
    made = {"": {}}
    for field in sorted(axes):
        values = axes[field]
        if type(values) != "list" or not values:
            return struct(variants = {}, problem = "grid: %s's values are %s, not a list of one value or more" % (field, json.encode(values)))
        named = {}
        for name, fields in made.items():
            for value in values:
                part = _grid_part(value)
                if part == None or not _named(part):
                    return struct(variants = {}, problem = "grid: %s's value %s can't name a variant: name the variants in a dict" % (field, json.encode(value)))
                variant = (name + "_" if name else "") + field + part
                if variant in named:
                    return struct(variants = {}, problem = "grid: %s's values %s and %s both name the variant `%s`: give the values in one unit, or name the variants in a dict" % (
                        field,
                        json.encode(named[variant][field]),
                        json.encode(value),
                        variant,
                    ))
                named[variant] = dict(fields, **{field: value})
        made = named
    return struct(
        variants = {name: json.encode(fields) for name, fields in made.items()},
        problem = None,
    )

def grid(**axes):
    """A sweep's variants: every combination of `axes`' values.

    `grid(wn = [{"um": 1.0}, {"um": 1.2}], wp = [{"um": 2.5}])` is two
    variants, `wn1p0um_wp2p5um` and `wn1p2um_wp2p5um`, each named by its
    fields and values, a quantity's unit with its number, so that
    `grid(wn = [{"um": 1}, {"nm": 1}])` is two, `wn1um` and `wn1nm`. Two
    values that would still name one variant, as `1` and `"1"`, fail when
    the BUILD file loads, naming both (`grid_variants`).

    Args:
      **axes: Each a field of the block's parameters and a list of its
        values, as a variant's dict states each.

    Returns:
      `ledare_sweep`'s `variants`: a dict from each variant's name to its
      fields, as `json.encode` gives them.
    """
    found = grid_variants(axes)
    if found.problem:
        fail(found.problem)
    return found.variants

def _sweep_reports(layout = True):
    """The entries of a sweep's variant, in its order.

    Each its check and the suffix of the variant's target that it reads on
    its process. Ledare's own reports, each its field of the variant's
    record (`VariantReport`), or `layout`, the layout, whose cells give the
    variant's size; and each key of the PDK's list that the sweep tabulates
    (`_SWEPT_KEYS`), of the variant's sign-off reports, whose entry projects
    the report of the run that answers it or says its status
    (`_sweep_key_entry_test`), and `_runs`, the variant's entry of the runs
    that no such key answers (`_sweep_runs_entry_test`). Of a variant of a
    sweep without layout (`layout`), the spec check before layout, the keys
    that a circuit alone may answer (`_CIRCUIT_KEYS`) and `_runs`, of its
    circuit-only sign-off reports (`_circuit_checks`).
    """
    reports = [("schematic", "report")]
    if not layout:
        return reports + [(key, "circuit_signoff_reports") for key in _CIRCUIT_KEYS + [_SWEEP_RUNS]]
    reports += [
        ("layout", "layout"),
        ("lvs", "lvs_report"),
        ("extracted", "postlayout_report"),
        ("symmetry", "symmetry_report"),
        ("matching", "matching_report"),
    ]
    return reports + [(key, "signoff_reports") for key in _SWEPT_KEYS + [_SWEEP_RUNS]]

# A sweep's variant's entry of its merged parameters on the process,
# `<variant>_<pdk>_parameters`, whatever the sweep's checks, whose file's
# digest the record holds (`VariantReport.parameters_sha256`), so that a
# tool given the file holds it to the variant's.
_SWEEP_PARAMETERS = ("parameters", "parameters")

# The checks of a variant's entries that are no key of a PDK's list:
# Ledare's own reports, the layout and the variant's parameters, of which a
# test's sweep stands in by the check (`rules_for_tests.sweep`'s
# `stand_ins`), where it stands in for a key's run's report by the field of
# the record that the run fills.
_SWEEP_OWN_CHECKS = ["schematic", "layout", "lvs", "extracted", "symmetry", "matching", _SWEEP_PARAMETERS[0]]

def sweep_problem(name, variants, pdk, children = {}, clear = {}, exceptions = False, layout = True, checks = None, placements = [], stages = DEFAULT_STAGES, child_stages = {}):
    """Why `ledare_sweep`'s arguments can't make a sweep, or None.

    A variant's name is of `_SWEEP_NAME_CHARACTERS`, its fields a dict as
    `json.encode` gives it, which `sweep_parts` can split into the block's
    own and its children's; and no two of the sweep's targets, nor of the
    files that they name as outputs, have one name, of those that it
    declares on its process with or without its layout (`sweep_targets`):
    the sweep's own, its variants', their values and entries, and its child
    variants' and their values, as `x` and `x_facts` would, as `x` declares
    `<name>_x_facts`, or `x` and `x_<pdk>_parameters.binpb`, a file of `x`'s
    parameters, which Bazel would refuse when the BUILD file loads.

    Args:
      name: The sweep's name.
      variants: Its `variants`.
      pdk: Its process.
      children: Its `children`, or its fields alone.
      clear: Its `clear`.
      exceptions: Whether it names an exceptions file of its own, with which
        it declares `<name>_facts`, `<name>_exceptions_extract`,
        `<name>_estimates` and `<name>_estimates_entry`.
      layout: Whether its variants, and their children's, have a layout.
      checks: The checks that its entries are of, or None for all
        (`rules_for_tests.sweep`'s `checks`).
      placements: The parents that a test's sweep declares
        (`rules_for_tests.sweep`'s `placements`).
      stages: The number of its block's stages, which it states, by which
        its variants' pools' rounds are declared.
      child_stages: Dict from a field of its children to the number of the
        child's stages, which it states.

    Returns:
      Why not, or None.
    """
    if not variants:
        return "%s: give its variants, `variants = {\"base\": json.encode({})}` or `grid(...)`" % name
    for variant in variants:
        if not _named(variant):
            return "%s: its variant's name %s isn't of letters, digits, `_`, `-` and `.` alone, which a target's name and its table read whole" % (name, json.encode(variant))

        # Its target, `<name>_<variant>`, is a variant's, whose name doesn't
        # end in `_library` (`library_name_problem`).
        if (name + "_" + variant).endswith("_library"):
            return "%s: its variant %s would be `%s_%s`, and no variant's name ends in `_library`, which names the library of an unfinished target: name the variant otherwise" % (name, json.encode(variant), name, variant)
    parts = _sweep_parts(name, variants, children, clear)
    if parts.problem:
        return parts.problem
    entries = [check for check, _ in _sweep_reports(layout) if not checks or check in checks]
    found = _sweep_targets(
        name,
        list(variants),
        pdk,
        [check for check in entries if check not in _SWEPT_KEYS and check != _SWEEP_RUNS] + [_SWEEP_PARAMETERS[0]],
        keys = [check for check in entries if check in _SWEPT_KEYS or check == _SWEEP_RUNS],
        layout = layout,
        children = {variant: list(found.children) for variant, found in parts.variants.items()},
        exceptions = exceptions,
        placements = placements,
        stages = stages,
        child_stages = child_stages,
    )
    for target, whose in found.names.items():
        if len(whose) > 1:
            return "%s: %s and %s would both declare `%s`: name the variant otherwise" % (name, whose[0], whose[1], target)
    return None

_SweepEntryInfo = provider(
    doc = "A sweep's entry: its variant, its check and the files of the report that the table reads, and the entry's own file.",
    fields = {
        "check": "The report's field of the variant's record (`VariantReport`), \"layout\", or \"parameters\", the variant's merged parameters, whose digest the record holds; a key of the PDK's list (`_sweep_key_entry_test`); or \"pdk\", the sweep's entry of its PDK (`_sweep_pdk_entry_test`).",
        "files": "The Files of the report that the table reads: a spec check's shards, the layout's cells, another check's report, a key's run's report, or none of a key's status; of the sweep's entry of its PDK, the block's figures for its transients, or none.",
        "own": "The entry's own File, which it writes at analysis: a key's (`SweepKey`), the PDK's (`SweepPdk`), or None.",
        "variant": "The variant's name in the sweep, or \"\" for an entry of the sweep's own.",
    },
)

def _sweep_report_files(target, check):
    """The files of `target`, a report of `check`, that a sweep's table reads.

    Of a spec check, its shards, `<name>_<shard>.txtpb`; of the layout, its
    cells, `<prefix>_cells.binpb` of `<prefix>_layout`; of another check,
    its report, `<name>.binpb`. A report that stands in for one in a test,
    a key's run's among them, names its outputs alike."""
    name = target.label.name
    files = target[DefaultInfo].files.to_list()
    if check == "estimates":
        # The sweep's merge of its own exceptions file over its block's:
        # what the sweep's own file takes of every kind of estimate, which
        # the merge writes where it applies them.
        return [file for file in files if file.basename == "sweep_estimates.binpb"]
    if check in ("schematic", "extracted"):
        return [file for file in files if file.basename.startswith(name + "_") and file.extension == "txtpb"]
    if check == "layout":
        return [file for file in files if file.basename == name.removesuffix("_layout") + "_cells.binpb"]
    return [file for file in files if file.basename == name + ".binpb"]

def _sweep_entry_test_result(ctx, check, files, own = None):
    """A sweep's entry's providers: a test whose outputs are `files` and `own`.

    A test only so that the sweep's suite can name it, which Bazel expands
    into a top-level target of each entry: it passes where its files built,
    which its runfiles and its default outputs are.
    """
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(run, "#!/bin/sh\nexit 0\n", is_executable = True)
    outputs = ([own] if own else []) + files
    return [
        DefaultInfo(
            executable = run,
            files = depset(outputs),
            runfiles = ctx.runfiles(files = outputs),
        ),
        _SweepEntryInfo(check = check, files = files, own = own, variant = ctx.attr.variant),
    ]

def _sweep_entry_impl(ctx):
    files = _sweep_report_files(ctx.attr.report, ctx.attr.check)
    if not files:
        fail("%s: %s has no file of the %s report that a sweep's table reads" % (ctx.label, ctx.attr.report.label, ctx.attr.check))
    return _sweep_entry_test_result(ctx, ctx.attr.check, files)

def _sweep_own_file(ctx, message, fields):
    """`<name>.txtpb`, the text of `fields`, a sweep.proto `message`.

    Each field that is set alone, so that the file states what it says.
    """
    own = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    ctx.actions.write(own, "\n".join([
        "# proto-file: ledare/sweep/sweep.proto",
        "# proto-message: ledare.%s" % message,
        "",
        proto.encode_text(fields),
    ]))
    return own

# The check of a sweep's variant's entry of the runs of its sign-off reports
# that no key that the sweep tabulates answers, `<sweep>_<variant>+_runs_entry`
# (`_sweep_runs_entry_test`): no key's, as a key begins with a letter.
_SWEEP_RUNS = "_runs"

def _sweep_key(key, status, title = "", reason = "", runs = [], reports = ""):
    """A `SweepKey`, as `proto.encode_text` takes it: its fields that are set."""
    return struct(**{
        name: value
        for name, value in [("key", key), ("status", status), ("title", title), ("reason", reason), ("runs", runs), ("reports", reports)]
        if value
    })

def _sweep_run(tool, field, keys, report = "", stem = ""):
    """A `SweepRun`, as `proto.encode_text` takes it: its fields that are set."""
    return struct(**{
        name: value
        for name, value in [("tool", tool), ("field", field), ("keys", keys), ("report", report), ("stem", stem)]
        if value
    })

def _sweep_projected(ctx, reports, projected):
    """The reports of `projected`, runs of `reports`, and what a file says of each.

    Each run's report, which fills the field of the record named by its
    family where it is the family's run (`families`); and in a test, one
    that stands in for the report of that field (`stand_ins`).

    Returns:
      A struct of `files`, the reports, and `runs`, each a `SweepRun`.
    """
    files = []
    runs = []
    for run in projected:
        chosen = reports.families.get(run.family)
        field = run.family if chosen and chosen.report == run.report else ""
        stand_in = ctx.attr.stand_ins.get(field) if field else None
        found = _sweep_report_files(stand_in, field) if stand_in else [run.report]
        if len(found) != 1:
            fail("%s: %s has %d files of the %s report that a sweep's table reads, not one" % (ctx.label, stand_in.label, len(found), field))
        files += found
        runs.append(_sweep_run(str(run.tool), field, run.keys, found[0].short_path))
    return struct(files = files, runs = runs)

def _sweep_key_entry_impl(ctx):
    key = ctx.attr.key
    reports = ctx.attr.reports[LedareSignoffReportsInfo]
    entry = reports.entries.get(key)

    # The one run that answers the key, so that the entry's failure is that
    # run's alone; a run that no key that the sweep tabulates answers is the
    # variant's entry of the other runs' (`_sweep_runs_entry_test`).
    projected = _sweep_projected(ctx, reports, [entry.run] if entry and entry.run else [])
    owner = str(ctx.attr.reports.label)
    if entry == None:
        said = _sweep_key(key, "unlisted", runs = projected.runs, reports = owner)
    else:
        said = _sweep_key(key, entry.status, entry.title, entry.reason, runs = projected.runs, reports = owner)
    return _sweep_entry_test_result(ctx, key, projected.files, own = _sweep_own_file(ctx, "SweepKey", said))

def _sweep_other_runs(runs, keys):
    """Of `runs`, those that answer none of `keys`, in their order."""
    return [run for run in runs if not [key for key in run.keys if key in keys]]

def _sweep_runs_entry_impl(ctx):
    reports = ctx.attr.reports[LedareSignoffReportsInfo]
    projected = _sweep_projected(ctx, reports, _sweep_other_runs(reports.runs, ctx.attr.keys))
    said = _sweep_key(_SWEEP_RUNS, "run" if projected.runs else "", runs = projected.runs, reports = str(ctx.attr.reports.label))
    return _sweep_entry_test_result(ctx, _SWEEP_RUNS, projected.files, own = _sweep_own_file(ctx, "SweepKey", said))

# A sweep's entry, `<sweep>_<variant>_<check>_entry`: a test of one report of
# a variant, whose default outputs are that report's files, so that the
# sweep's suite expands into a top-level target of each report, which Bazel
# analyses and builds apart, and the build's events name each one's own root
# causes (proposals/done/bazel_sweeps.md, "What the macro expands to").
_sweep_entry_test = rule(
    implementation = _sweep_entry_impl,
    test = True,
    attrs = {
        "check": attr.string(mandatory = True),
        "report": attr.label(mandatory = True),
        # The variant, or "" for the sweep's own, its estimates' entry.
        "variant": attr.string(),
    },
)

def _sweep_check_impl(ctx):
    files = depset(transitive = [found[DefaultInfo].files for found in ctx.attr.rounds])
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(run, "\n".join([
        "#!/bin/sh",
        "echo '%s: built the first planning round of the spec pool before layout of each of its variants (%d): their parameters and netlists, not their layouts, their pools after layout, nor what a search plans later'" % (ctx.label, len(ctx.attr.rounds)),
        "",
    ]), is_executable = True)
    return [DefaultInfo(executable = run, runfiles = ctx.runfiles(transitive_files = files))]

# A sweep's check, `<sweep>_check`, the one test of a sweep's that isn't
# `manual`, so that `bazel test //...` holds a sweep that is kept beside its
# block: it passes where the first planning round of each variant's spec pool
# before layout built, `<sweep>_<variant>_<pdk>_simulations_plan_0`
# (`first_round_name`), with the sweep's `tests`, which builds the variant's
# parameters and netlist, needs no layout and solves nothing
# (decisions/blocks.md, "A sweep's targets are `testonly`, ...").
_sweep_check_test = rule(
    implementation = _sweep_check_impl,
    test = True,
    attrs = {
        "rounds": attr.label_list(mandatory = True),
    },
)

# A sweep's entry of a key of the PDK's list, `<sweep>_<variant>+<key>_entry`
# (`sweep_entry_name`): a test whose default outputs are its file,
# `<name>.txtpb` (`SweepKey`), which says the key's status on the variant from
# its sign-off reports (`LedareSignoffReportsInfo`) and the run that answers
# it, and that run's report, so that a failed run fails the entries of its own
# keys alone, both keys of a run that answers two, and an entry's failure is
# its one run's; of a key that no run answers, its file alone, a status,
# which the reader takes as no report (docs/proposals/done/pdk_packages.md,
# "Sweeps").
_sweep_key_entry_test = rule(
    implementation = _sweep_key_entry_impl,
    test = True,
    attrs = {
        "key": attr.string(mandatory = True),
        # The variant's sign-off reports, `<variant>_<pdk>_signoff_reports`,
        # or of a target without a layout its circuit-only ones.
        "reports": attr.label(mandatory = True, providers = [LedareSignoffReportsInfo]),
        # Of a test's sweep (`rules_for_tests.sweep`'s `stand_ins`), the
        # targets that stand in for the variant's reports, by the field of
        # the record that each fills: a key whose run fills that field
        # projects the stand-in's report in place of the run's.
        "stand_ins": attr.string_keyed_label_dict(),
        "variant": attr.string(mandatory = True),
    },
)

# A sweep's variant's entry of the other runs of its sign-off reports,
# `<sweep>_<variant>+_runs_entry`: a test whose default outputs are its file,
# `<name>.txtpb` (`SweepKey`, of the key `_runs`), which names each run of the
# variant's sign-off reports that no key that the sweep tabulates (`keys`)
# answers, decided at analysis from the reports' provider, as a PDK may answer
# a family under keys of its own alone, and their reports: so that every run
# of the target is built by one entry of the sweep, whatever its list's keys,
# and its failure is seen. Of no such run, its file alone, no report.
_sweep_runs_entry_test = rule(
    implementation = _sweep_runs_entry_impl,
    test = True,
    attrs = {
        # The keys that the sweep tabulates, whose entries build their runs.
        "keys": attr.string_list(),
        # As `_sweep_key_entry_test`'s.
        "reports": attr.label(mandatory = True, providers = [LedareSignoffReportsInfo]),
        "stand_ins": attr.string_keyed_label_dict(),
        "variant": attr.string(mandatory = True),
    },
)

def _sweep_pdk_entry_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    if getattr(info, "carries_forms", False):
        fail("%s: %s carries child_forms (%s), and ledare_sweep of a target that carries child_forms isn't supported yet" % (
            ctx.label,
            info.block,
            format_child_forms(info.child_forms),
        ))
    pdk = ctx.attr.pdk
    check_process(info, pdk)

    # Each key as every variant's sign-off reports answer it, of a layout
    # or of a circuit alone (`signoff_runs`), with the run that answers it,
    # the field that the run fills, of its family's run, and its keys; and
    # the runs that no key that the sweep tabulates answers, which each
    # variant's entry of the other runs builds.
    listed = signoff_runs(info.pdks[pdk], not ctx.attr.layout)
    of_key = {}
    for group in listed.groups:
        for key in group.keys:
            of_key[key] = group

    def run_of(group):
        return _sweep_run(str(group.tool.label), group.family if group.legacy else "", group.keys, stem = group.report)

    def said(key):
        entry = listed.entries.get(key)
        runs = [run_of(of_key[key])] if key in of_key else []
        if entry == None:
            return _sweep_key(key, "unlisted", runs = runs)
        return _sweep_key(key, entry.status, entry.title, entry.reason, runs = runs)

    own = _sweep_own_file(ctx, "SweepPdk", struct(
        pdk = pdk,
        block = info.block,
        keys = [said(key) for key in ctx.attr.keys],
        untabulated = [said(key) for key in listed.entries if key not in ctx.attr.keys],
        others = [run_of(group) for group in _sweep_other_runs(listed.groups, ctx.attr.keys)],
    ))

    # The block's own figures for its devices' transients on the PDK, by
    # which `volts` counts the voltages as its voltage test holds them.
    figures = info.transient_figures_files.get(pdk)
    return _sweep_entry_test_result(ctx, "pdk", [figures] if figures else [], own = own)

# A sweep's entry of its PDK, `<sweep>_pdk_entry`: a test whose default
# outputs are its file, `<name>.txtpb` (`SweepPdk`), what the PDK's list
# gives of each key that the sweep tabulates, each as its variants' sign-off
# reports answer it, and of the keys that the sweep doesn't tabulate, and
# the block's own label, which it writes at analysis from the block's
# provider; and the block's figures for its devices' transients on the PDK,
# so that the sweep's reader, which depends on no `PdkInfo`, reads them by
# the build's events where they built and does without where they didn't
# (docs/proposals/done/pdk_packages.md, "Sweeps").
_sweep_pdk_entry_test = rule(
    implementation = _sweep_pdk_entry_impl,
    test = True,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The keys that the sweep tabulates, in its order.
        "keys": attr.string_list(),
        # Whether the sweep draws its variants' layouts (`ledare_sweep`'s
        # `layout`).
        "layout": attr.bool(default = True),
        "pdk": attr.string(mandatory = True),
        # "", as the sweep's own.
        "variant": attr.string(),
    },
)

def _sweep_manifest_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    entries = []
    for line in ctx.attr.entries:
        label, variant, check = line.split("|")
        entries.append(struct(label = label, variant = variant, check = check))
    own = []
    for line in ctx.attr.own:
        label, variant = line.split("|")
        own.append(struct(label = label, variant = variant))
    ctx.actions.write(out, "\n".join([
        "# proto-file: ledare/sweep/sweep.proto",
        "# proto-message: ledare.SweepManifest",
        "",
        proto.encode_text(struct(
            sweep = ctx.attr.sweep,
            pdk = ctx.attr.pdk,
            variants = ctx.attr.variants,
            entries = entries,
            own = own,
        )),
    ]))
    return [DefaultInfo(files = depset([out]))]

# A sweep's own targets, `<sweep>_manifest.txtpb`, a `ledare.SweepManifest`
# (ledare/sweep/sweep.proto), by which its reader reads a build's event file:
# each entry's label, variant and check, each "<label>|<variant>|<check>",
# and each variant's own targets, "<label>|<variant>". Labels as strings, so
# that it depends on none of them and builds whatever they do.
_sweep_manifest = rule(
    implementation = _sweep_manifest_impl,
    attrs = {
        "entries": attr.string_list(),
        "own": attr.string_list(),
        "pdk": attr.string(mandatory = True),
        "sweep": attr.string(mandatory = True),
        "variants": attr.string_list(),
    },
)

def _sweep_table_arguments(block, pdk, layout = True):
    """The arguments of a sweep's table program that its macro gives.

    The block's label, `block`, a string, so that no reader depends on the
    block's provider; the process; and each check that reads the
    electromigration check's pool beside it, which its `volts` column
    counts, each the field of the record that its report fills
    (`_pool_check_argument`). Of a sweep without layout (`layout`),
    `--no-layout`, whose table has no column of a layout's checks, and those
    checks that read no cells alone, which its variants run
    (`_CIRCUIT_POOL_CHECKS`).
    """
    checks = _SWEPT_POOL_CHECKS if layout else _CIRCUIT_POOL_CHECKS
    return ["--block=" + block, "--pdk=" + pdk] + ([] if layout else ["--no-layout"]) + [
        "--pool-check=" + _pool_check_argument(check, traits)
        for check, traits in checks.items()
    ]

def _sweep_own_estimates(ctx, pdk):
    """What a sweep's own file declines and overrides of Ledare's estimates.

    The `TakenEstimates` File of its own of every kind on its process, which
    its merge writes (`_sweep_estimates`, `ctx.attr.estimates`) where it
    applies them, and which its record names; none without a file.
    """
    if not ctx.attr.estimates:
        return []
    found = ctx.attr.estimates[_SweptEstimatesInfo]
    if found.pdk != pdk:
        fail("%s: the sweep's estimates are of %s, not %s" % (ctx.label, found.pdk, pdk))
    return [found.own]

def _sweep_all_impl(ctx):
    pdk = ctx.attr.pdk
    table = ctx.actions.declare_file(ctx.label.name + ".txt")
    record = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    args = ctx.actions.args()
    args.add_all(_sweep_table_arguments(ctx.attr.block, pdk, ctx.attr.layout))
    args.add_all(ctx.attr.variants, format_each = "--variant=%s")

    # Each entry's report, and its own file, of a key's entry (`SweepKey`)
    # and of the PDK's (`SweepPdk`), whose report is the block's figures for
    # its devices' transients, by which `volts` counts the voltages as its
    # voltage test holds them, as the reader takes them of the build's
    # events.
    inputs = []
    for entry in ctx.attr.entries:
        found = entry[_SweepEntryInfo]
        for file in found.files:
            args.add("--report=%s|%s|%s" % (found.variant, found.check, file.path))
            inputs.append(file)
        if found.own:
            args.add("--entry=%s|%s|%s" % (found.variant, found.check, found.own.path))
            inputs.append(found.own)

    # Each variant's child variants and its own target, and what the
    # sweep's own file declines and overrides of Ledare's estimates, which
    # the record names.
    args.add_all(ctx.attr.children, format_each = "--child=%s")
    args.add_all(ctx.attr.targets, format_each = "--target=%s")
    for found in _sweep_own_estimates(ctx, pdk):
        args.add("--sweep-estimates-file=" + found.path)
        inputs.append(found)
    args.add("--table=" + table.path)
    args.add("--record=" + record.path)
    single_cpu_action(
        ctx,
        runner = ctx.attr._table[DefaultInfo].files_to_run,
        args = [args],
        inputs = inputs,
        outputs = [table, record],
        mnemonic = "LedareSweepTable",
        progress_message = "Writing the table of %{label}",
    )
    return [DefaultInfo(files = depset([table, record]))]

# A sweep's table where every report built, `<sweep>_all`: the table, `.txt`,
# and the record, `.txtpb`, a `ledare.SweepReport`, which the table program
# (ledare/sweep/sweep_table.rs) assembles of the entries' reports and renders,
# as the reader does of a build's event file.
_sweep_all = rule(
    implementation = _sweep_all_impl,
    attrs = {
        # The label of the block that the sweep sweeps, which the record
        # names, as its own target names it.
        "block": attr.string(mandatory = True),
        # Each variant's child variants, "<variant>|<field>|<label>".
        "children": attr.string_list(),
        # Each variant's entries and the sweep's entry of its PDK.
        "entries": attr.label_list(providers = [_SweepEntryInfo]),
        # The sweep's merge of its own estimates (`_sweep_estimates`), or None.
        "estimates": attr.label(providers = [_SweptEstimatesInfo]),
        # Whether the sweep draws its variants' layouts (`ledare_sweep`'s
        # `layout`).
        "layout": attr.bool(default = True),
        "pdk": attr.string(mandatory = True),
        # Each variant's own target, "<variant>|<label>", as its spec
        # reports name their block, which the record names
        # (`VariantReport.target`).
        "targets": attr.string_list(),
        # The variants, in the sweep's order.
        "variants": attr.string_list(),
        "_table": attr.label(
            default = Label("//ledare/sweep:sweep_table_program"),
            executable = True,
            cfg = "exec",
        ),
    },
)

def _sweep_reader_arguments_impl(ctx):
    manifest = ctx.file.manifest
    args = _sweep_table_arguments(ctx.attr.block, ctx.attr.pdk, ctx.attr.layout) + ["--manifest=" + _rlocationpath(ctx, manifest)]
    args += ["--child=" + found for found in ctx.attr.children]
    args += ["--target=" + found for found in ctx.attr.targets]
    out = _arguments_file(ctx, args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, manifest]),
    )]

# The arguments of a sweep's reader, `<sweep>_table`, a file of them, one a
# line, which it reads (`@` and its path in the runfiles): what
# `_sweep_table_arguments` gives and its manifest's path in the runfiles,
# with the manifest in its runfiles. It depends on no block's or PDK's
# provider, so that an analysis failure of either doesn't keep the reader
# from reading the build's events: the block's figures for its transients
# and what the PDK gives it, it reads of its sweep's entry of its PDK
# (`_sweep_pdk_entry_test`), by the events, where it built.
_sweep_reader_arguments = rule(
    implementation = _sweep_reader_arguments_impl,
    attrs = {
        # The block's label, as `_sweep_all`'s.
        "block": attr.string(mandatory = True),
        # As `_sweep_all`'s.
        "children": attr.string_list(),
        "layout": attr.bool(default = True),
        "manifest": attr.label(mandatory = True, allow_single_file = [".txtpb"]),
        "pdk": attr.string(mandatory = True),
        "targets": attr.string_list(),
    },
)

def _sweep_reader_impl(ctx):
    table = ctx.attr._table[DefaultInfo].files_to_run.executable
    arguments = ctx.attr.arguments[DefaultInfo].files.to_list()
    if len(arguments) != 1:
        fail("%s: its arguments are %d files, not one" % (ctx.label, len(arguments)))

    # The program itself, no script, so that it finds its runfiles by their
    # tree or by their manifest, whichever Bazel made (`--noenable_runfiles`
    # makes none but the manifest); its file of arguments by its path in
    # them, which `bazel run` gives it in its environment and it reads first,
    # so that no shell quotes the path, and, run from `bazel-bin` directly,
    # where nothing names it, at a path of its runfiles' root that the
    # program knows (`READER_ARGUMENTS` in ledare/sweep/sweep_table.rs).
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = table, is_executable = True)
    return [
        DefaultInfo(
            executable = executable,
            runfiles = ctx.runfiles(
                files = [table],
                root_symlinks = {"ledare_sweep_table_arguments.args": arguments[0]},
            ).merge_all([
                ctx.attr._table[DefaultInfo].default_runfiles,
                ctx.attr.arguments[DefaultInfo].default_runfiles,
            ]),
        ),
        RunEnvironmentInfo(environment = {
            "LEDARE_SWEEP_TABLE_ARGUMENTS": _rlocationpath(ctx, arguments[0]),
        }),
    ]

# A sweep's reader, `<sweep>_table`: the table program
# (ledare/sweep/sweep_table.rs) on the reader's file of arguments
# (`_sweep_reader_arguments`), which `bazel run` names in its
# `LEDARE_SWEEP_TABLE_ARGUMENTS`, with the arguments that it is given after
# them: `--events`, `--table` and `--record`.
_sweep_reader = rule(
    implementation = _sweep_reader_impl,
    executable = True,
    attrs = {
        "arguments": attr.label(mandatory = True),
        "_table": attr.label(
            default = Label("//ledare/sweep:sweep_table_program"),
            executable = True,
            cfg = "target",
        ),
    },
)

# The implementation of `ledare_sweep`, whose `doc` says what it makes, and
# of its fixture for Ledare's tests (`rules_for_tests.sweep`), which puts
# targets of its own in the place of some reports (`stand_ins`), or beside a
# variant's own (`own_stand_ins`), makes entries of some checks alone
# (`checks`), to show how the reader attributes each failure, and declares
# parents of the sweep's own that place given children (`placements`), to
# show which a sweep's variant may place.
def _ledare_sweep_impl(
        name,
        visibility,
        block,
        pdk,
        variants,
        layout,
        simulation_stages,
        verification,
        children,
        child_simulation_stages,
        clear,
        exceptions,
        tests,
        pex,
        stand_ins = None,
        own_stand_ins = None,
        checks = None,
        placements = None,
        undrawable = None,
        **kwargs):
    # A macro that inherits attributes takes the others as `kwargs`, of
    # which `_sweep_with_stand_ins` has none.
    if kwargs:
        fail("%s: no sweep takes %s" % (name, ", ".join(sorted(kwargs))))

    # Its own label, its repository's name included, which it marks its
    # variants with: the label of no other target, in any package or module.
    sweep = str(native.package_relative_label(name))

    # Its block's label, as the sweep names it, a string, which its reader,
    # depending on no block's provider, takes, and its record names where
    # its entry of its PDK, which states the block's own label, as of a
    # block named by an alias, didn't build.
    block_label = "//%s:%s" % (block.package, block.name)
    children = children or {}
    clear = clear or {}
    if not pdk or pdk != pdk.strip():
        fail("%s: pdk = %s must be a non-empty PDK name" % (name, json.encode(pdk)))
    layout = True if layout == None else layout
    problem = pex_problem(name, layout, pex)
    if problem:
        fail(problem)
    simulation_stages = simulation_stages or 0
    if simulation_stages < 0:
        fail("simulation_stages: %s's simulation_stages is %d, not a positive int, or 0, the default, for its block's" % (name, simulation_stages))

    # Each child's count of stages, as a string, as no attribute holds a
    # dict of ints.
    child_stages = {}
    for field, count in (child_simulation_stages or {}).items():
        if field not in children:
            fail("child_simulation_stages: %s states the stages of `%s`, which isn't a field of its `children` (%s)" % (name, field, ", ".join(children) or "none"))
        if not count.isdigit() or int(count) < 1:
            fail("child_simulation_stages: %s's count for `%s` is %s, not a positive int as a string, as `{\"%s\": \"3\"}`" % (name, field, json.encode(count), field))
        child_stages[field] = int(count)

    # The tests that its variants' spec checks plan and report alone, as a
    # report names them (the runner's `--test`), each once; the runner
    # refuses one that the spec doesn't have, naming its tests.
    tests = tests or []
    for test in tests:
        if not test.startswith("test_") or test == "test_":
            fail("tests: %s names %s, not a test as a report names it, `test_<name>`" % (name, json.encode(test)))
    if len(tests) != len({test: None for test in tests}):
        fail("tests: %s names a test twice: %s" % (name, ", ".join(tests)))

    stand_ins = stand_ins or {}
    own_stand_ins = own_stand_ins or {}
    reports = [(check, suffix) for check, suffix in _sweep_reports(layout) if not checks or check in checks] + [_SWEEP_PARAMETERS]

    # Its variants' names, and that no two of its targets have one name, of
    # those that it declares on its process with or without its layout.
    problem = sweep_problem(
        name,
        variants,
        pdk,
        children,
        clear,
        exceptions = exceptions != None,
        layout = layout,
        checks = checks,
        placements = list(_placements(placements or {})),
        stages = simulation_stages or DEFAULT_STAGES,
        child_stages = child_stages,
    )
    if problem:
        fail(problem)

    def label(target):
        return str(native.package_relative_label(":" + target))

    # Its own declines and overrides of Ledare's estimates, from its file,
    # over the block's, which every variant of the block inherits: the
    # file's extraction, as a target's, by the sweep's facts, and the
    # block's files with them over them (`_sweep_estimates`).
    estimates = None
    if exceptions:
        if not in_package(exceptions, native.package_relative_label(name)):
            fail("exceptions: %s's exceptions (%s) must be a file of its package" % (name, exceptions))
        extract = _facts_and_extraction(
            name,
            [pdk],
            layout,
            True,
            [],
            exceptions,
            base_facts = block.same_package_label(block.name + "_facts"),
            testonly = True,
        )
        estimates = ":" + name + "_estimates"
        _sweep_estimates(
            name = name + "_estimates",
            testonly = True,
            block = block,
            exceptions = exceptions,
            extract = extract,
            pdk = pdk,
            sweep = sweep,
            visibility = _private(),
        )

    def variant_of(target, of, values, fields, variant_clear, stages, stages_argument, own_children = {}, own_verification = None, own_estimates = None, own_tests = None):
        """A variant of `of` that the sweep makes, and its own targets.

        `target`, and its values, `values`, its own fields over its block's
        parameters, which may set any field, as the sweep's
        (`_sweep_values`).
        """
        _sweep_values(
            name = "%s_%s" % (values, pdk),
            testonly = True,
            block = of,
            kind = "parameters",
            pdk = pdk,
            values = fields,
            sweep = sweep,
            visibility = _private(),
        )
        _sweep_variant(
            name = target,
            block = of,
            children = own_children,
            clear = variant_clear,
            estimates = own_estimates,
            exceptions = None,
            golden_spdx = None,
            inherit_estimates = True,
            layout = layout,
            layout_golden = None,
            pex = pex,
            undrawable = bool(undrawable),
            parameters_files = {pdk: ":%s_%s" % (values, pdk)},
            processes = [],
            requirements_files = {},
            shard_count = 1,
            simulation_stages = stages,
            size = "small",
            stages_argument = stages_argument,
            sweep = sweep,
            tests = own_tests,
            unfinished = [],
            unsimulated = {},
            verification = own_verification,
            visibility = visibility,
        )

        # Its own targets, whose failure is the variant's, once: its `name`,
        # its code without its layout's, its parameters, their file and
        # values, and its requirements.
        return [
            target,
            target + "_schematic",
            "%s_%s_parameters" % (target, pdk),
            "%s_%s_parameters_file_binary" % (target, pdk),
            "%s_%s" % (values, pdk),
            "%s_%s_requirements" % (target, pdk),
        ]

    entries = []
    listed = []
    own = []
    child_variants = []

    # Each variant's own target, as its spec reports name their block, a
    # variant's `block` (`_ledare_variant_impl`), which its record names.
    variant_targets = ["%s|//%s:%s_%s" % (variant, native.package_name(), name, variant) for variant in variants]
    parts = _sweep_parts(name, variants, children, clear).variants
    for variant in variants:
        target = name + "_" + variant
        found = parts[variant]

        # A variant of each child whose fields it changes, which the
        # variant places in the child's field: of the child that `children`
        # names, its fields over the child's, as the sweep's own.
        mine = []
        placed = {}
        for field, child in found.children.items():
            named = _sweep_child(name, variant, field)
            child_target = named.target
            mine += variant_of(
                child_target,
                children[field],
                named.values,
                child.fields,
                child.clear,
                child_stages.get(field, 0),
                "`child_simulation_stages = {\"%s\": \"%%d\"}`" % field,
            )
            placed[field] = ":" + child_target
            child_variants.append("%s|%s|%s" % (variant, field, label(child_target)))

        # Its fields over the block's parameters on the PDK, which may set
        # any field, the sweep's verification, and the sweep's declines and
        # overrides over the block's.
        mine = variant_of(
            target,
            block,
            name + "_values_" + variant,
            found.fields,
            found.clear,
            simulation_stages,
            "`simulation_stages = %d`",
            own_children = placed,
            own_verification = verification,
            own_estimates = estimates,
            own_tests = tests,
        ) + mine
        own += ["%s|%s" % (label(each), variant) for each in mine]
        if variant in own_stand_ins:
            own.append("%s|%s" % (own_stand_ins[variant], variant))

        # A test's stand-ins for the variant's sign-off reports, by the field
        # of the record that each fills, which each key's entry whose run
        # fills that field projects in place of the run's report.
        key_stand_ins = {}
        for found, stand_in in stand_ins.items():
            of, _, field = found.partition("|")
            if of == variant and field not in _SWEEP_OWN_CHECKS:
                key_stand_ins[field] = stand_in
        for check, suffix in reports:
            entry = _sweep_entry_name(target, check, key = check in _SWEPT_KEYS or check == _SWEEP_RUNS)
            report = ":%s_%s_%s" % (target, pdk, suffix)
            if check == _SWEEP_RUNS:
                _sweep_runs_entry_test(
                    name = entry,
                    size = "small",
                    keys = [found for found, _ in reports if found in _SWEPT_KEYS],
                    reports = report,
                    stand_ins = key_stand_ins,
                    variant = variant,
                    tags = ["manual"],
                    visibility = visibility,
                )
            elif check in _SWEPT_KEYS:
                _sweep_key_entry_test(
                    name = entry,
                    size = "small",
                    key = check,
                    reports = report,
                    stand_ins = key_stand_ins,
                    variant = variant,
                    tags = ["manual"],
                    visibility = visibility,
                )
            else:
                _sweep_entry_test(
                    name = entry,
                    size = "small",
                    check = check,
                    report = stand_ins.get("%s|%s" % (variant, check)) or report,
                    variant = variant,
                    tags = ["manual"],
                    visibility = visibility,
                )
            entries.append(":" + entry)
            listed.append("%s|%s|%s" % (label(entry), variant, check))

    # The sweep's own estimates, an entry of its suite of no variant's, its
    # merge's file of the sweep's own (`_sweep_estimates`), which fails where
    # the extraction or the merge refuses the file, and which its reader
    # reads by the build's events, as it reads a report, so that it runs,
    # and names their failure, whatever failed, where `name_all` takes them
    # as an input; and its variants' failures by it are their reports', as a
    # shared stage's.
    reported = list(entries)

    # The sweep's entry of its PDK, of no variant's: what the PDK's list
    # gives of each key that the sweep tabulates, and of those that it
    # doesn't, and the block's figures for its transients, which its reader
    # reads by the build's events, as it reads a report, where it built, and
    # does without where it didn't, as the reader depends on no `PdkInfo`;
    # and which `name_all` takes as an input.
    entry = name + "_pdk_entry"
    _sweep_pdk_entry_test(
        name = entry,
        size = "small",
        block = block,
        keys = [check for check, _ in reports if check in _SWEPT_KEYS],
        pdk = pdk,
        tags = ["manual"],
        visibility = visibility,
        **({"layout": False} if not layout else {})
    )
    entries.append(":" + entry)
    reported.append(":" + entry)
    listed.append("%s||pdk" % label(entry))
    if exceptions:
        entry = name + "_estimates_entry"
        _sweep_entry_test(
            name = entry,
            size = "small",
            check = "estimates",
            report = ":%s_estimates" % name,
            variant = "",
            tags = ["manual"],
            visibility = visibility,
        )
        entries.append(":" + entry)
        listed.append("%s||estimates" % label(entry))

    # A test's parents of the sweep's own, each placing the children that
    # it is given, its `name` and its parameters, built on the first
    # variant's files, manual as what the build refuses: of Ledare's own
    # tests alone, as they declare a sweep's rules directly.
    if placements and not _of_ledare_tests(native.package_relative_label(name)):
        fail("%s: `placements` declares a sweep's own variants' rules directly, for Ledare's tests of which children a sweep's variant may place, in the packages of Ledare's own tests alone (%s in Ledare's repository)" % (native.package_relative_label(name), LEDARE_FIXTURES))
    first = name + "_" + list(variants)[0]
    for parent, placing in _placements(placements or {}).items():
        target = name + "_" + parent
        _sweep_parameters(
            name = "%s_%s_parameters" % (target, pdk),
            testonly = True,
            block = block,
            children = placing,
            layoutless = not layout,
            pdk = pdk,
            source = "//%s:%s on %s" % (native.package_name(), target, pdk),
            sweep = sweep,
            tags = ["manual"],
            visibility = _private(),
        )
        _sweep_block(
            name = target,
            testonly = True,
            deps = [block],
            block = "//%s:%s" % (native.package_name(), target),
            children = placing,
            layoutless = not layout,
            processes = [pdk],
            parameters_files = {pdk: ":%s_%s_parameters" % (first, pdk)},
            requirements_files = {pdk: ":%s_%s_requirements" % (first, pdk)},
            exceptions = ":%s_exceptions_extract" % first,
            sweep = sweep,
            tags = ["manual"],
            visibility = _private(),
        )

    # Its one test that no wildcard skips: the first planning round of each
    # variant's spec pool before layout on its PDK, with its `tests`, which
    # draws nothing and solves nothing (`_sweep_check_test`). Every other
    # target that draws a variant's layout or reads its reports is `manual`
    # (`_block_checks`' `swept`).
    _sweep_check_test(
        name = name + "_check",
        size = "small",
        testonly = True,
        rounds = [
            ":" + first_round_name(spec_pool_name(checks_name(name + "_" + variant, pdk)))
            for variant in variants
        ],
        visibility = visibility,
    )

    # The suite of the entries, which Bazel expands into one top-level target
    # of each report, for `bazel build` as for `bazel test`.
    native.test_suite(
        name = name,
        testonly = True,
        tests = entries,
        tags = ["manual"],
        visibility = visibility,
    )
    _sweep_manifest(
        name = name + "_manifest",
        testonly = True,
        entries = listed,
        own = own,
        pdk = pdk,
        sweep = sweep,
        variants = list(variants),
        tags = ["manual"],
        visibility = visibility,
    )
    _sweep_all(
        name = name + "_all",
        testonly = True,
        block = block_label,
        children = child_variants,
        entries = reported,
        estimates = ":%s_estimates" % name if exceptions else None,
        pdk = pdk,
        targets = variant_targets,
        variants = list(variants),
        tags = ["manual"],
        visibility = visibility,
        # Only where it is set, so that a sweep's targets that draw state
        # what they did.
        **({"layout": False} if not layout else {})
    )

    # The reader, which reads a build's event file by the manifest, and
    # depends on no report, so that it runs whatever failed.
    _sweep_reader_arguments(
        name = name + "_table_arguments",
        testonly = True,
        block = block_label,
        children = child_variants,
        manifest = ":" + name + "_manifest",
        pdk = pdk,
        targets = variant_targets,
        tags = ["manual"],
        visibility = _private(),
        **({"layout": False} if not layout else {})
    )
    _sweep_reader(
        name = name + "_table",
        testonly = True,
        arguments = ":%s_table_arguments" % name,
        tags = ["manual"],
        visibility = visibility,
    )

def _of_ledare_tests(label):
    """Whether `label` is of a package of Ledare's own tests.

    One under `LEDARE_FIXTURES`, //ledare/tests/..., in Ledare's own
    repository, compared by the repository's name, as a module that uses
    Ledare may have a package of that path.
    """
    return label.repo_name == _LEDARE.repo_name and ("//%s/" % label.package).startswith(LEDARE_FIXTURES)

def _placements(placements):
    """`rules_for_tests.sweep`'s `placements`, by parent.

    A dict from each parent's name to a dict from a field to the child that
    it places there, of "<parent>|<field>" keys.
    """
    found = {}
    for key, child in placements.items():
        parent, _, field = key.partition("|")
        if not parent or not field:
            fail("placements: %s isn't \"<parent>|<field>\"" % json.encode(key))
        found.setdefault(parent, {})[field] = child
    return found

ledare_sweep = macro(
    doc = """A sweep of a block's parameters on a PDK, as Bazel targets: a
variant of the block for each variant, every check of the block at it, and
the table of them (docs/sweeps.md, "A sweep as Bazel targets";
proposals/done/bazel_sweeps.md). Load it from `@ledare//ledare/sweep:sweep.bzl`,
in any package:

```python
load("//ledare/sweep:sweep.bzl", "grid", "ledare_sweep")

ledare_sweep(
    name = "widths",
    block = "//blocks/inverter",
    pdk = "gf180mcuD",
    variants = grid(
        wn = [{"um": 1.0}, {"um": 1.2}],
        wp = [{"um": 2.5}, {"um": 3.0}],
    ),
)
```

Creates, every target named `name` or `name_...`:

* `name_<variant>`, a variant of `block` for each variant, with every target
  that `ledare_variant` makes, its fields merged over the block's parameters
  on `pdk`, from `name_values_<variant>`, which the sweep writes as
  `ledare_values` does, and the block's requirements. A sweep's variant may
  set and clear any field of the block's parameters, wherever its package
  is, where another variant outside the block's package sets only what the
  block exposes, `[(ledare.variant) = true]`. It takes what the block takes
  of Ledare's estimates, with the sweep's own over them (`exceptions`), and
  the block's figures for its devices' transients (`ledare_variant`'s
  `inherit_estimates`), and runs the sweep's `verification`, or the
  block's. Every target that the sweep declares is `testonly`, so that
  Bazel refuses it to every target that isn't, every block's and every
  variant's that no sweep made, through any attribute; and its
  LedareBlockInfo carries the sweep's label, so that it is a child of no
  other sweep's variant and no variant's block, which every rule that
  builds a block on another refuses, naming the variant and the sweep; its
  tests are tagged `manual`, so that no wildcard runs them, and so are its
  targets that draw its layout or read its reports, its layout's build
  targets, its LVS and extraction, and its tables' binaries, which have no
  launchers, so that no wildcard builds them; and it declares no suite of a
  check.
* `name_<variant>_child_<field>-`, for a variant that changes the fields of
  a child that `children` names, a variant of that child at them, from
  `name_values_<variant>_child_<field>-`, which the variant places in that
  field (`ledare_variant`'s `children`), a variant of the sweep's as its
  parent is.
* `name_<variant>_<check>_entry`, a test for each report of each variant
  whose default outputs are the report: the spec check before layout,
  `schematic`, and with a layout `layout`, whose cells give its size,
  `lvs`, the spec check after layout, `extracted`, `symmetry` and
  `matching`; and of every variant, `parameters`, its merged parameters on
  the process, `name_<variant>_<pdk>_parameters`, whose file's digest the
  record holds. It passes where its report built.
* `name_<variant>+<key>_entry`, with a layout, a test for each key of the
  PDK's sign-off list that a sweep tabulates, today's toolbox's, as `drc`,
  `antenna`, `well_bias` or `voltages`, `+` parting the variant, which no
  variant's name holds, from the key, whose default outputs are its file,
  `name_<variant>+<key>_entry.txtpb`, which says the key's status and the
  run of `name_<variant>_<pdk>_signoff_reports` that answers it, and that
  run's report, so that a run that fails fails the entries of its own keys
  alone; of a key that no run answers, its file alone, a status, no
  report. Of a sweep with `layout = False`, those of the keys that a
  circuit alone may answer, of
  `name_<variant>_<pdk>_circuit_signoff_reports`.
* `name_<variant>+_runs_entry`, with a layout, a test whose default outputs
  are its file, which names each run of the variant's sign-off reports that
  no key that the sweep tabulates answers, as one of a key of the PDK's
  own, and their reports, so that the sweep builds every run, whatever the
  PDK's list's keys.
* `name_pdk_entry`, a test whose default outputs are its file,
  `name_pdk_entry.txtpb`, what the PDK's list says of each key, and the
  block's figures for its devices' transients, which the reader reads
  where it built.
* `name`, a `test_suite` of the entries, which Bazel expands into one
  top-level target of each report, so that each is analysed and built
  apart: `bazel build --keep_going` of it builds every report that it can.
* `name_all`, the table, `name_all.txt`, and the record, `name_all.txtpb`, a
  `ledare.SweepReport`, of every report, which builds where every report
  did.
* `name_manifest`, `name_manifest.txtpb`, the sweep's own targets.
* `name_table`, the reader, a binary that reads a build's event file
  (`bazel build --build_event_json_file=<file>`) by the manifest, and prints
  the table of what built, each failure in its variant's row: `--events`,
  the event file; `--table` and `--record`, where to write them. Each
  report's failure is its own check's, in its column, the variant's other
  columns standing; the failure of one of a variant's own targets is the
  variant's error, once. It depends on no block's or PDK's provider.
* `name_check`, the sweep's one test that isn't `manual`: it passes where the
  first planning round of each variant's spec pool before layout on `pdk`
  built, with `tests`, which builds the variant's parameters and netlist,
  needs no layout and solves nothing. It doesn't prove a variant's layout,
  its pool after layout, or what a search plans in a later round.

Its other targets that draw or simulate are manual: `bazel build` and `bazel
test` of a wildcard of rules, `//...` or `:all`, draw no variant's layout and
simulate nothing of it, and select no test of the sweep's but `name_check`. A
wildcard of every target, `:*` or `//...:*`, selects the files that rules
generate too, a variant's GDS, LVS report and extraction among them, and so
builds them. Building the sweep by its name builds every report, as its suite
names its entries.""",
    implementation = _ledare_sweep_impl,
    attrs = {
        "block": attr.label(
            doc = "The block that the sweep sweeps, its `name`, e.g. \"//blocks/inverter\".",
            mandatory = True,
            providers = [LedareBlockInfo],
            configurable = False,
        ),
        "child_simulation_stages": attr.string_dict(
            doc = """Dict from a field of `children` to its child's spec
checks' pools' most result-dependent simulation stages, which each variant
that the sweep makes of that child states (`ledare_variant`'s
`simulation_stages`), a positive int as a string, as no attribute holds a
dict of ints: `{"load": "3"}`; the child's own where none is given.""",
            configurable = False,
        ),
        "children": attr.string_keyed_label_dict(
            doc = """Dict from a field of the block's children to the child
whose fields a variant changes there, the block's child or another of its
code, e.g. `{"load": "//blocks/inverter"}`, as no macro can read a block's
children when BUILD files load. A variant's dict that sets that field, a
dict of the child's fields, and a path of `clear` that begins with it, are
the child's: the sweep makes a variant of the child at them,
`name_<variant>_child_<field>-`, which the variant places there, its field
ending with `-`, which no field's name holds, so that no child's targets are
another's of a field that begins with its field.""",
            configurable = False,
        ),
        "clear": attr.string_list_dict(
            doc = """Dict from a variant's name to the fields of the block's
parameters that its merge clears before its fields merge over them
(`ledare_variant`'s `clear`), each a path of field names joined by `.`,
`{"least_wires": ["wire_width"]}`, a singular field too; a path that begins
with a field of `children` clears the child's field.""",
            configurable = False,
        ),
        "exceptions": attr.label(
            doc = """A `.txtpb` file of the package, a `ledare.Exceptions`
whose `target` is the sweep's name, of `estimate_decline` and
`estimate_override` entries alone: what every variant takes of Ledare's
estimates in place of what the block takes of the same estimate, as a
block's exceptions file states its own, each reason naming the sweep in the
variants' files of them. The record says which are the sweep's.""",
            allow_single_file = [".txtpb"],
            configurable = False,
        ),
        "layout": attr.bool(
            doc = """Whether the variants have a layout, as each states it
(`ledare_variant`'s `layout`): True, the default, for a sweep that draws the
block's layout and its children's, which each must have, and checks them as
the block's checks do; False for a sweep without layout, of a block with one
or without, whose variants and their child variants draw none and have no
layout, fill, DRC, LVS, extraction or check after layout. Each has its spec
check before layout, as every check before layout, which leaves each test
that needs the drawn layout, as one that reads `layout().area`, Unchecked,
which the table says below it; and the circuit-only sign-off of the circuit
from its schematic: the circuit's sign-off, the well bias, the device sizes,
the MOS capacitors' gate area and the speed-critical fanout, as the table's
`signoff`, and each check that reads the electromigration check's pool beside
it and no drawn cells, the pool planned from that circuit, as its `volts`.
The table has no column of a layout's checks.""",
            default = True,
            configurable = False,
        ),
        "pdk": attr.string(
            doc = "The PDK, one of the block's, e.g. \"gf180mcuD\".",
            mandatory = True,
            configurable = False,
        ),
        "pex": attr.string(
            doc = """How much of the extracted wiring the
simulations of each variant's spec check after layout have, as
`ledare_variant`'s `pex` states it, its children's variants' too: `"full"`,
the default, `"reduced"` or `"aggressively_reduced"`, to explore sizes
faster. Confirm the candidates in a sweep that states none. The table says
below it how far each variant's wiring was reduced.""",
            configurable = False,
        ),
        "simulation_stages": attr.int(
            doc = """The number of the swept block's simulation stages,
`ledare_block`'s `simulation_stages`, which the sweep states for each
variant that it makes of the block (`ledare_variant`'s), where it isn't
Ledare's default, 1; or 0, the default, which states none. A variant's
analysis fails where it differs from the block's, naming the sweep and
this argument.""",
            configurable = False,
        ),
        "tests": attr.string_list(
            doc = """The tests of the spec that each variant's spec checks plan
and report alone, each as a report names it, `test_<name>`, as a spec
test's `--test` names them: `["test_gain", "test_offset"]`; none, the
default, for every test. A test that the spec doesn't have fails the
checks' planning, naming the spec's tests. The variants of children that
it makes check every test of their own.""",
            configurable = False,
        ),
        "variants": attr.string_dict(
            doc = """Dict from each variant's name to the fields that it sets
over the block's parameters on the PDK, a dict as `json.encode` gives it, as
`ledare_values` takes its values (no attribute holds a nested dict):
`{"base": json.encode({}), "wide": json.encode({"wn": {"um": 1.5}})}`, or
`grid(...)`. A name is of letters, digits, `_`, `-` and `.`.""",
            mandatory = True,
            configurable = False,
        ),
        "verification": attr.label(
            doc = """A `ledare_verification` whose bench and spec every
variant's checks run in place of the block's (`ledare_variant`'s
`verification`), of the block's parameters and requirements messages, e.g.
a spec of the tests in question; None, the default, for the block's.""",
            configurable = False,
        ),
    },
)

# `ledare_sweep` with targets of a test's own in the place of some reports,
# for Ledare's tests of how the reader and the table attribute each failure
# (`rules_for_tests.sweep`). Its variants are its own sweep's, by its own
# label, as `ledare_sweep`'s are.
_sweep_with_stand_ins = macro(
    doc = """`ledare_sweep`, with a test's own targets in the place of some
reports and beside some variants' own targets, and entries of some checks
alone; every attribute of `ledare_sweep`'s stated.""",
    implementation = _ledare_sweep_impl,
    inherit_attrs = ledare_sweep,
    attrs = {
        "checks": attr.string_list(
            doc = "The checks that it makes entries of, of the sweep's (`_sweep_reports`), as a test's sweep makes some alone; all where empty.",
            configurable = False,
        ),
        "own_stand_ins": attr.string_keyed_label_dict(
            doc = "Dict from a variant to a target that its manifest lists as one of the variant's own.",
            configurable = False,
        ),
        "placements": attr.string_keyed_label_dict(
            doc = """Dict from "<parent>|<field>" to a child, for each of
which the sweep declares a parent of its own, `name_<parent>`, a variant's
`name` of the sweep's, and its parameters on the process, each placing the
children that it is given, built on the first variant's files and tagged
manual: which children a sweep's variant may place. Of the packages of
Ledare's own tests alone, //ledare/tests/... in Ledare's repository, as it
declares a sweep's rules directly.""",
            configurable = False,
        ),
        "stand_ins": attr.string_keyed_label_dict(
            doc = "Dict from \"<variant>|<check>\" to a target whose report stands in for the variant's.",
            configurable = False,
        ),
        "undrawable": attr.bool(
            doc = """Whether its variants' layouts can't be drawn, so that the
simulation pools that read them carry `no-pool-gate`, which `pool_gate` skips,
while their spec pools before layout stay listed. Of a test's sweep whose
variant's layout can't be drawn, whose spec check before layout, which reads
none of the layout, the test holds to build and pass all the same
(decisions/specs.md, "A spec check before layout reads none of the block's
layout, ..."). Whatever it says, its variants' targets that draw their layouts
or read their reports are `manual`, as every sweep's are.""",
            configurable = False,
        ),
    },
)

def _requirements(name, package, processes, requirements_files, verification, file_binary_visibility):
    """Builds the deterministic binary requirement files (`.binpb`) by PDK.

    Stage 1 compiles each PDK's raw file of `requirements_files` (if any) via
    `_block_proto_binary` (`name_<pdk>_requirements_file_binary`), and Stage 2
    checks required fields, bounds, and quantities via
    `//ledare/params:merge_parameters --kind=requirements`, writing
    `name_<pdk>_requirements.binpb`. A block without a file builds from none,
    which checks that its spec's requirements message has no required fields
    (such as `NoRequirements`).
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
                pdk = pdk,
                src = file,
                verification = verification,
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
            verification = verification,
            visibility = _package_default(),
        )
        built[pdk] = ":" + target
    return built

def _merged_parameters(name, package, processes, parameters_files, parameters_message, descriptors, children, layout, file_binary_visibility):
    """Builds the deterministic binary parameter files (`.binpb`) by PDK.

    Stage 1 compiles each PDK's raw file of `parameters_files` (if any) via
    `_block_proto_binary` (`name_<pdk>_parameters_file_binary`), so a
    comment-only edit reruns Stage 1 alone. Stage 2 fills in a parent's
    `children` and checks the whole via
    `//ledare/params:merge_parameters --kind=parameters` (`_block_parameters`),
    writing `name_<pdk>_parameters.binpb`.
    """
    built = {}
    for pdk in processes:
        target = name + "_" + pdk + "_parameters"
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
                message = parameters_message,
                out = name + "_" + pdk + "_parameters_file.binpb",
                pdk = pdk,
                src = file,
                visibility = file_binary_visibility,
            )
            file_bin = ":" + file_bin
        _block_parameters(
            name = target,
            out = target + ".binpb",
            descriptors = descriptors,
            message = parameters_message,
            source = "//%s:%s on %s" % (package, name, pdk),
            file_binary = file_bin,
            children = children,
            layoutless = not layout,
            pdk = pdk,
            visibility = _package_default(),
        )
        built[pdk] = ":" + target
    return built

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

# The LVS test's arguments, a file of them, as `signoff_arguments`: LVS's
# reports, from its LedareLvsInfo, with them in its runfiles.
_lvs_arguments = rule(
    implementation = _lvs_arguments_impl,
    attrs = {
        # The layout's `name_<pdk>_lvs_report`.
        "lvs": attr.label(mandatory = True, providers = [LedareLvsInfo]),
    },
)

def _layout_targets(name, block, pdk, unfinished_exceptions = "", spec = True, unsimulated = [], test_tags = [], testonly = None, manual = False, interface_declarations = None):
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
      test_tags: What its tests are tagged beside their check's tag
        (`_block_checks`).
      testonly: True where its targets are `testonly`, a sweep's variant's
        (`_block_checks`), or None for the package's default.
      manual: Whether its build targets that a wildcard would build are
        `manual` too, of a sweep's variant (`_block_checks`' `swept`).
      interface_declarations: Optional label of a binary `PhysicalInterface`
        declarations override file for `pdk`.
    """

    # What its build targets that a wildcard would build are tagged.
    built_tags = ["manual"] if manual else []

    # The layout's targets are private to the package: elsewhere, a layout is
    # only used through name_<pdk>_gds, which fails to build, printing the
    # entries, if the block is unfinished there.
    private = _private()
    _layout_reference(
        name = name + "_layout_reference",
        testonly = True,
        block = block,
        pdk = pdk,
        visibility = private,
    )
    layout = ":" + layout_name(name)
    gds = name + ".gds"
    interface_attrs = {}
    if interface_declarations != None:
        interface_attrs["interface_declarations"] = interface_declarations
    block_layout(
        name = layout_name(name),
        testonly = testonly,
        block = block,
        pdk = pdk,
        gds = gds,
        cells = name + "_cells.binpb",
        drawing = name + "_drawing.binpb",
        circuit = name + "_circuit.binpb",
        interface_identity = name + "_interface_identity.binpb",
        physical_interface = name + "_physical_interface.binpb",
        # What a block drawn from its stick diagram reads of the variant
        # beside its parameters, as Stick's programs read it.
        parameters_binary = ":" + name + "_parameters_binary",
        schematic_circuit = ":" + name + "_schematic_circuit",
        tags = built_tags,
        visibility = private,
        **interface_attrs
    )

    # Unvalidated candidate PhysicalInterface and InterfaceReport written even
    # when validation fails so inspection never depends on validation success.
    # Exposed via `layout_output_files` (rather than `filegroup`) so placing
    # them in `data` does not inherit `block_layout`'s default runfiles and
    # pull `LedarePhysicalInterfaceValidate` into inspection consumers.
    layout_output_files(
        name = name + "_interface_candidate",
        testonly = testonly,
        layout = layout,
        output_group = "interface_candidate",
        tags = ["manual"],
        visibility = private,
    )
    layout_output_files(
        name = name + "_interface_report",
        testonly = testonly,
        layout = layout,
        output_group = "interface_report",
        tags = ["manual"],
        visibility = private,
    )

    # What each of the actions that draw a block from its stick diagram
    # wrote, which `bazel build` of this shows: the rows' declarations and
    # the statements that they draw by, the rows placed, and the expansion,
    # in binary and as text (ledare/layout/stick/diagram.py). None for a
    # layout of Python's.
    native.filegroup(
        name = name + "_stick",
        testonly = testonly,
        srcs = [layout],
        output_group = "stick",
        tags = built_tags,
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
        testonly = testonly,
        srcs = [layout],
        output_group = "choices",
        tags = built_tags,
        visibility = _package_default(),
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
        testonly = testonly,
        srcs = [layout],
        output_group = "layout_script",
        tags = built_tags,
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
        tags = built_tags,
        visibility = [Label("//framework_tests/private:__pkg__")] + _private(),
    )

    # The drawn cells and the schematic's circuit, which framework_tests reads
    # to hold each cell's record of the channels that it draws to its shapes
    # and its devices (framework_tests/private/drawn_fingers_test.rs). A
    # test's alone, as the GDS files are.
    native.filegroup(
        name = name + "_cells_files",
        testonly = True,
        srcs = [layout],
        output_group = "cells",
        tags = built_tags,
        visibility = [Label("//framework_tests/private:__pkg__")] + _private(),
    )

    # LVS runs at the same time as extraction, and the LVS test, the spec
    # test after layout, and framework_tests/private read its report.
    layout_lvs(
        name = name + "_lvs_report",
        testonly = testonly,
        layout = layout,
        spice = name + ".spice",
        report = lvs_report_name(name),
        netgen_report = name + "_lvs.report",
        tags = built_tags,
        visibility = [Label("//framework_tests/private:__pkg__")] + private,
    )

    # framework_tests reads every block's extraction's typed result
    # (framework_tests/private/extraction_message_test.rs).
    layout_extraction(
        name = extraction_name(name),
        testonly = testonly,
        layout = layout,
        extraction = name + "_extraction.binpb",
        tags = built_tags,
        visibility = [Label("//framework_tests/private:__pkg__")] + private,
    )

    # An image of the layout, for people and agents to look at. Built
    # only on request, also if the block fails its checks.
    _layout_render(
        name = name + "_render",
        testonly = testonly,
        gds = gds,
        layout = layout,
        out = name + ".png",
        tags = ["manual"],
        visibility = private,
    )

    # A Mask-only page that shows the filled GDS with KLayout layer properties
    # plus Devices and Nets highlighting from the block's cells and circuit, to
    # pan and zoom in a browser or a T3 Code reply. Built only on request, as
    # the render is.
    layout_view(
        name = name + "_gds_view",
        testonly = testonly,
        html = name + "_gds_view.html",
        layout = layout,
        mask_only = True,
        tags = ["manual"],
        visibility = private,
    )

    # framework_tests reads every block's view, whose regions it holds
    # (framework_tests/private/layout_view_regions_test.py).
    layout_view(
        name = name + "_view",
        testonly = testonly,
        html = name + "_view.html",
        layout = layout,
        summary = name + "_view_summary.txt",
        tags = ["manual"],
        visibility = [Label("//framework_tests/private:__pkg__")] + _private(),
    )
    layout_gds(
        name = name + "_gds",
        testonly = testonly,
        layout = layout,
        unfinished_exceptions = unfinished_exceptions,
        unsimulated = unsimulated,
        validations = [block],
        without_spec = not spec,
        # Not built by `bazel build //...`, only by what needs it.
        tags = ["manual"] if unfinished_exceptions or unsimulated or not spec or manual else [],
        visibility = _package_default(),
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
        tags = test_tags,
        visibility = _package_default(),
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
# `SymmetryReadings`), a build action (ledare/signoff/symmetry/read.rs,
# one program for every block and PDK, which carries none of the block's
# code) given what the pool's planning is given (`symmetry_inputs`): the
# netlist extracted from the layout, from its extraction's
# LedareExtractionInfo, which must be of the layout, and the layout's
# circuit, process and cells, from its LedareLayoutInfo; the block's parameters,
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
        # ledare/signoff/symmetry/read.rs.
        "_reader": attr.label(
            default = "//ledare/signoff/symmetry:read",
            executable = True,
            cfg = "exec",
        ),
    }),
)

def _symmetry_report_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    report = ctx.actions.declare_file(ctx.label.name + ".binpb")
    readings = ctx.file.readings
    descriptor = layout.pdk_info.descriptor

    # The layout's extraction's typed result, whose passives' sizes in whole
    # nanometres the drops share currents by (extraction.proto's
    # `Device.size`), which the extraction measured in its own unit of
    # length, so that the report reads no setting of the simulator's
    # (decisions/netlists_and_simulation.md, "Code that reads an extracted
    # netlist reads its typed result, ..."); and the layout's cells, that
    # extraction's, whose strips and plates hold its passives' points
    # (decisions/signoff.md, "The symmetry check reads the cells that its
    # extraction was extracted from, ...").
    extraction = extraction_result(ctx.label, layout, ctx.attr.extraction[LedareExtractionInfo])
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "report",
            "--circuit=" + layout.circuit.path,
            "--pdk=" + layout.pdk,
            "--descriptor=" + descriptor.path,
            "--extraction=" + extraction.path,
            "--cells=" + layout.cells.path,
            "--readings=" + readings.path,
            "--report=" + report.path,
        ],
        inputs = [layout.circuit, descriptor, extraction, layout.cells, readings],
        outputs = [report],
        mnemonic = "LedareSymmetryReport",
        progress_message = "Comparing the parasitics of %{label}",
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The symmetry check's report, `<name>.binpb`, a build action that writes
# it whether or not the layout passes (`report` of
# ledare/signoff/symmetry/symmetry_report.rs, one program for every block
# and PDK, which carries none of the block's code): of the layout's circuit
# and process, and its cells, from its LedareLayoutInfo, the PDK's
# descriptor from its PdkInfo, the extraction's typed result, whose
# passives' sizes and points it reads, and its readings
# (`_symmetry_readings`), whose cards it reads in place of the extracted
# netlist; not what the block lists, which its test reads.
_symmetry_report = rule(
    implementation = _symmetry_report_impl,
    attrs = {
        # The layout's `name_<pdk>_extraction`, which must be of the layout.
        "extraction": attr.label(mandatory = True, providers = [LedareExtractionInfo]),
        # The block's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The block's `name_<pdk>_symmetry_readings`.
        "readings": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The check's program, ledare/signoff/symmetry:symmetry_report.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    },
)

# The checks that the symmetry test reads (in `INVARIANT_CHECKS`):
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

_MatchingIndexInfo = provider(
    doc = """A block's or variant's own tested index on a process, and its
effective children's `LedareMatchingEvidenceInfo`, which its
`name_<pdk>_matching_index` returns to its matching report and to its
`name_<pdk>_matching_evidence`, in its package alone.""",
    fields = {
        "children": """Dict from each field of the target's effective
children to that child's `LedareMatchingEvidenceInfo` on `pdk`, in
`LedareBlockInfo.children` order.""",
        "index": "The File of the target's tested index, a binary `MatchingIndex`.",
        "label": "The target's repository-qualified canonical Label.",
        "pdk": "The process.",
    },
)

_MatchingReportInfo = provider(
    doc = """A block's or variant's matching evidence on a process, which its
`name_<pdk>_matching_report` writes beside its report and returns to its
`name_<pdk>_matching_evidence`, in its package alone.""",
    fields = {
        "evidence": "The File of the target's matching evidence, a binary `MatchingEvidence`.",
        "label": "The target's repository-qualified canonical Label.",
        "pdk": "The process.",
    },
)

def _matching_index_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    children = effective_matching_evidence(ctx.label, info, ctx.attr.base, ctx.attr.children, pdk)
    args = ["--pdk=" + pdk, "--target=" + str(info.label)]
    inputs = []
    if info.layout:
        if not ctx.attr.drawn:
            fail("%s: %s has a layout, so its matching index requires `drawn`" % (ctx.label, info.block))
        drawn = ctx.attr.drawn[LedareLayoutInfo]
        process = layout_process(ctx.label, info, drawn)
        if process != pdk:
            fail("%s: the layout is %s's on %s, not on %s" % (ctx.label, info.block, process, pdk))
        args.append("--cells=" + drawn.cells.path)
        inputs.append(drawn.cells)
    elif ctx.attr.drawn:
        fail("%s: %s has no layout, so its matching index takes no `drawn`" % (ctx.label, info.block))

    # Each child once, by its label: two fields can name one target.
    labels = {str(child.label): True for child in children.values()}
    index = ctx.actions.declare_file(ctx.label.name + ".binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr._program[DefaultInfo].files_to_run,
        args = args + ["--child=" + label for label in sorted(labels)] + ["--index=" + index.path],
        inputs = inputs,
        outputs = [index],
        mnemonic = "LedareMatchingIndex",
        progress_message = "Indexing the tested cells of %{label}",
    )
    return [
        DefaultInfo(files = depset([index])),
        _MatchingIndexInfo(children = children, index = index, label = info.label, pdk = pdk),
    ]

# A block's or variant's tested index on a process, `name_<pdk>_matching_index`,
# a binary MatchingIndex (ledare/signoff/matching/matching_index.proto) that
# ledare/signoff/matching:matching_index writes of its label, the top of the
# cells that its layout action drew (`drawn`, none without a layout) and its
# effective children's labels, the children of its LedareBlockInfo, whose
# `LedareMatchingEvidenceInfo` it gathers, for a variant from its block's
# `name_<pdk>_matching_evidence` overlaid with its own `children`. Its
# matching report reads the index as `--self-index` and those of the targets
# below it as `--tested-index` (decisions/signoff.md, "A matching report
# knows which cells blocks' own tests check from a tested index of each
# target, ..."). Private, testonly and manual, as the report is.
_matching_index = rule(
    implementation = _matching_index_impl,
    attrs = {
        # For a variant, its base block's `<base>_<pdk>_matching_evidence`;
        # None for a block.
        "base": attr.label(providers = [LedareMatchingEvidenceInfo]),
        # The block's `name` (`name_library` for an unfinished block or one
        # without a spec), whose LedareBlockInfo names it and its children.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The target's own declared children's `<child>_<pdk>_matching_evidence`,
        # keyed by parameter field.
        "children": attr.string_keyed_label_dict(providers = [LedareMatchingEvidenceInfo]),
        # The target's `name_<pdk>_layout`, whose cells it fingerprints; None
        # of a target without a layout.
        "drawn": attr.label(providers = [LedareLayoutInfo]),
        "pdk": attr.string(mandatory = True),
        "_program": attr.label(
            default = Label("//ledare/signoff/matching:matching_index"),
            executable = True,
            cfg = "exec",
        ),
    },
)

def _matching_evidence_impl(ctx):
    own = ctx.attr.index[_MatchingIndexInfo]
    evidence = None
    if ctx.attr.report:
        measured = ctx.attr.report[_MatchingReportInfo]
        if measured.label != own.label or measured.pdk != own.pdk:
            fail("%s: the matching evidence is %s's on %s, not %s's on %s" % (ctx.label, measured.label, measured.pdk, own.label, own.pdk))
        evidence = measured.evidence
    return [
        DefaultInfo(files = depset([own.index] + ([evidence] if evidence else []))),
        LedareMatchingEvidenceInfo(
            children = own.children,
            evidence = evidence,
            index = own.index,
            indices = depset([own.index], transitive = [child.indices for child in own.children.values()]),
            label = own.label,
            pdk = own.pdk,
        ),
    ]

# What the matching reports of a block's or variant's parents read of it on a
# process, `name_<pdk>_matching_evidence` (LedareMatchingEvidenceInfo): its
# tested index, `index`'s, and those of every target below it, and, of a
# target with a layout, its matching evidence, which its own matching report
# writes (`report`). Every block and variant has one per process, a
# layoutless one too, testonly, manual and with the block's visibility, as
# `name_cells` has, so that a parent in another package or repository
# reaches it; it depends on the target's layout, its matching report and its
# children's own alone, so that a parent's report depends on none of their
# sign-off, simulations, extraction, DRC, LVS or exceptions. The report
# depends on the target's index, never on this, so that no target depends
# on itself.
_matching_evidence = rule(
    implementation = _matching_evidence_impl,
    attrs = {
        # The target's own `name_<pdk>_matching_index`.
        "index": attr.label(mandatory = True, providers = [_MatchingIndexInfo]),
        # The target's own `name_<pdk>_matching_report`, which writes its
        # evidence; None of a target without a layout.
        "report": attr.label(providers = [_MatchingReportInfo]),
    },
)

def _matching_scope_targets(name, block, pdk, draws, base, children, visibility):
    """Declares `<name>_<pdk>_matching_index` and `<name>_<pdk>_matching_evidence`.

    Args:
      name: The block's or the variant's name.
      block: The block's `name` (`name_library` for an unfinished block, or
        for one without a spec).
      pdk: The process.
      draws: Whether the target has a layout, whose `name_<pdk>_layout` the
        index reads and whose `name_<pdk>_matching_report` writes the
        evidence.
      base: For a variant, its base block's `<base>_<pdk>_matching_evidence`;
        None for a block.
      children: Dict from directly declared child field to that child's
        `<child>_<pdk>_matching_evidence` target.
      visibility: The block's visibility (`cells_visibility`), which its
        `name_<pdk>_matching_evidence` takes.
    """
    prefix = name + "_" + pdk
    _matching_index(
        name = prefix + "_matching_index",
        testonly = True,
        base = base,
        block = block,
        children = children,
        drawn = ":" + layout_name(prefix) if draws else None,
        pdk = pdk,
        tags = ["manual"],
        visibility = _private(),
    )
    _matching_evidence(
        name = prefix + "_matching_evidence",
        testonly = True,
        index = ":" + prefix + "_matching_index",
        # The matching report that `_layout_checks` declares beside the
        # layout, which writes the evidence.
        report = ":" + prefix + "_matching_report" if draws else None,
        tags = ["manual"],
        visibility = visibility,
    )

def _layout_render_impl(ctx):
    pdk_info = ctx.attr.layout[LedareLayoutInfo].pdk_info
    out = ctx.outputs.out
    inputs = [ctx.file.gds, pdk_info.manifest, pdk_info.descriptor]
    if pdk_info.layer_properties_file != None:
        inputs.append(pdk_info.layer_properties_file)
    single_cpu_action(
        ctx,
        runner = ctx.attr._render[DefaultInfo].files_to_run,
        args = [
            "--gds=" + ctx.file.gds.path,
            "--pdk-manifest=" + pdk_info.manifest.path,
            "--out=" + out.path,
        ],
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedareLayoutRender",
        progress_message = "Rendering layout %{label}",
    )
    return [DefaultInfo(files = depset([out]))]

_layout_render = rule(
    implementation = _layout_render_impl,
    attrs = {
        "gds": attr.label(mandatory = True, allow_single_file = [".gds"]),
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "out": attr.output(mandatory = True),
        "_render": attr.label(
            default = Label("//ledare/view/layout:render"),
            executable = True,
            cfg = "exec",
        ),
    },
)

def _matching_origins_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    pdk_info = info.pdks[pdk]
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
            "--pdk-manifest=" + pdk_info.manifest.path,
        ] + others.args + [
            "--origins=" + origins.path,
        ],
        inputs = depset([info.generator, parameters_file, pdk_info.manifest, pdk_info.descriptor] + others.files).to_list(),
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
    pdk_info = info.pdks[pdk]
    descriptor = pdk_info.descriptor

    # The PDK's matching configuration (`ledare_matching_config`): its
    # figures filled from its estimates, and poly's resistance.
    config = [pdk_info.matching] if pdk_info.matching else []

    # The block's layout, which its layout action drew: the check reads its
    # cells and the circuit beside them rather than drawing it.
    drawn = ctx.attr.drawn[LedareLayoutInfo]
    process = layout_process(ctx.label, info, drawn)
    if process != pdk:
        fail("%s: the layout is %s's on %s, not on %s" % (ctx.label, info.block, process, pdk))

    # Its own tested index, and those of the targets below it, at any
    # depth, which say which cells blocks' own tests check: the check reads
    # them rather than each child's cells again.
    own = ctx.attr.index[_MatchingIndexInfo]
    if own.label != info.label or own.pdk != pdk:
        fail("%s: the matching index is %s's on %s, not %s's on %s" % (ctx.label, own.label, own.pdk, info.label, pdk))
    tested = depset(transitive = [child.indices for child in own.children.values()]).to_list()

    # The evidence of its effective direct children with a layout, each
    # once, as two fields can name one target: what their own reports
    # measured of their cells, which the check compares the placed cells'
    # groups with rather than measuring them again. Not of the targets
    # further down, which a child's own report compared its placements with.
    children_evidence = depset([
        child.evidence
        for child in own.children.values()
        if child.evidence
    ]).to_list()
    report = ctx.actions.declare_file(ctx.label.name + ".binpb")

    # The target's matching evidence, of the same measurement, which its
    # parents' reports read: `<name>_<pdk>_matching_evidence.binpb`.
    evidence = ctx.actions.declare_file(ctx.label.name.removesuffix("_report") + "_evidence.binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "report",
            "--pdk=" + pdk,
            "--descriptor=" + descriptor.path,
            "--cells=" + drawn.cells.path,
            "--circuit=" + drawn.circuit.path,
            "--self-index=" + own.index.path,
        ] + [
            "--tested-index=" + file.path
            for file in tested
        ] + [
            "--child-evidence=" + file.path
            for file in children_evidence
        ] + [
            "--evidence=" + evidence.path,
        ] + [
            "--origins=" + ctx.file.origins.path,
        ] + [
            "--config=" + file.path
            for file in config
        ] + [
            "--report=" + report.path,
        ],
        inputs = depset([descriptor, drawn.cells, drawn.circuit, own.index, ctx.file.origins] + config + tested + children_evidence).to_list(),
        outputs = [report, evidence],
        mnemonic = "LedareMatchingReport",
        progress_message = "Measuring the matched groups of %{label}",
    )
    return [
        DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report])),
        _MatchingReportInfo(evidence = evidence, label = info.label, pdk = pdk),
    ]

# The matching check's report, `<name>.binpb`, a build action that
# writes it whether or not the layout passes (`report` of
# ledare/signoff/matching/matching_report.rs, one program for every block
# and PDK, which carries no block's code, given the PDK's descriptor and its
# matching configuration, whose figures the groups are held to and whose
# poly's resistance its wiring reads): as `--cells`
# and `--circuit`, the cells that the block's
# layout action drew and the circuit beside them, from its
# LedareLayoutInfo, which the check reads rather than drawing the layout;
# as `--self-index`, the block's own tested index (`index`,
# `name_<pdk>_matching_index`), and as `--tested-index`, those of the
# targets below it, at any depth, from its children's
# `name_<pdk>_matching_evidence`, which say which cells placed blocks' own
# tests check, by their fingerprints, rather than the check reading each
# child's cells again; as `--child-evidence`, the matching evidence of its
# effective direct children with a layout, of no target further down,
# which the check compares a placed child's groups with rather than
# measuring the child's cell by itself again; and as `--origins`, whose
# code each module that it places is (`_matching_origins`), so that a cell
# that another block's code made and that no test of its own checks fails
# it. Not what the block lists, which its test reads. Beside the report, its
# default output, the action writes the target's matching evidence of the
# same measurement (`--evidence`), which `_MatchingReportInfo` gives the
# target's `name_<pdk>_matching_evidence`.
_matching_report = rule(
    implementation = _matching_report_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_layout`, whose cells and circuit the check
        # reads.
        "drawn": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        # The block's `name_<pdk>_matching_index`, its own tested index and
        # its children's LedareMatchingEvidenceInfo.
        "index": attr.label(mandatory = True, providers = [_MatchingIndexInfo]),
        # The block's `name_origins`, whose code each placed module is.
        "origins": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        "pdk": attr.string(mandatory = True),
        # The check's program, ledare/signoff/matching:matching_report.
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
    },
)

def _matching_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    report = ctx.file.report
    listed = _listed_arguments(ctx, info, pdk, ["matching"])
    matching_estimates = sorted([
        e.name
        for e in info.pdks[pdk].estimates
        if e.fills == "signoff" and "matching" in e.readers
    ])
    estimate_args = []
    estimate_files = []
    if matching_estimates:
        reasons = _estimate_reasons(ctx, info, [pdk], "signoff")
        if reasons.files:
            estimate_args = reasons.args + ["--owns-estimate=" + name for name in matching_estimates]
            estimate_files = reasons.files
    guideline_args = [
        "--guideline-rule=" + rule
        for rule in info.pdks[pdk].guideline_matching_rules
    ]
    out = _arguments_file(ctx, [
        "matching",
        "--report=" + _rlocationpath(ctx, report),
    ] + listed.args + estimate_args + guideline_args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out, report] + listed.files + estimate_files),
    )]

# The matching test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see signoff/reading_tests):
# the check's report, the target's extracted exceptions and estimate
# decisions for `matching` on the process, and one `--guideline-rule=<rule>`
# per entry in `PdkInfo.guideline_matching_rules`, from its LedareBlockInfo.
# With the report, extracted exceptions, and estimate files in its runfiles.
_matching_arguments = rule(
    implementation = _matching_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
        # The check's `<name>_report`.
        "report": attr.label(mandatory = True, allow_single_file = [".binpb"]),
    },
)

def _matching_check(name, block, pdk, drawn, index, test_tags = []):
    """A matching check: its origins, its report and its test.

    Args:
      name: The test; its targets are `name_origins_tool`, `name_origins`,
        `name_report` and `name_arguments`.
      block: The block's `name`.
      pdk: The process.
      drawn: The block's `name_<pdk>_layout`, whose cells and circuit the
        check reads.
      index: The block's `name_<pdk>_matching_index`, its tested index and
        its children's.
      test_tags: What its test is tagged beside its check's tag
        (`_block_checks`).
    """
    private = _private()

    # The origins' program, which imports the block's code, by whose layout
    # it builds the schematic, to say whose code each module that it places
    # is: the check's program imports no block's code.
    py_binary(
        python_version = PYTHON_VERSION,
        name = name + "_origins_tool",
        testonly = True,
        main_module = "ledare.signoff.matching.matching_origins",
        deps = [Label("//ledare/signoff/matching:matching_origins"), block],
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
        block = block,
        drawn = drawn,
        index = index,
        origins = ":" + name + "_origins",
        pdk = pdk,
        # It draws nothing and carries no block's code: it reads the cells
        # and the circuit that the block's layout action wrote, the tested
        # indices of it and of the targets below it, whose code each placed
        # module is, and the `matching` that it holds the groups to, filled
        # from Ledare's estimates, from the PDK's answers file of it.
        runner = Label("//ledare/signoff/matching:matching_report"),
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
        tags = test_tags,
        visibility = _package_default(),
    )

# The checks that read the electromigration check's pool, that check's own
# among them, from `POOL_CHECK_SPECS` in `ledare/pdk_checks.bzl` (single source
# of truth for pool readings and required pools). A sweep checks each check here
# except the one that plans the pool, records each report in its field of the
# sweep's record named by the check's key (`VariantReport` in
# `ledare/sweep/sweep.proto`), and counts its shortfalls in its `volts` column
# by the tests' program's mode of that key (`reading counts`,
# `ledare/signoff/reading_tests/counts.rs`; its table program's `--pool-check`),
# as the electromigration check's in its `em` column.
_POOL_CHECKS = POOL_CHECK_SPECS

# The checks of `_POOL_CHECKS` that a sweep runs, by their keys, which it
# counts in its `volts` column: every one but that which plans the pool, the
# electromigration check, whose column, `em`, the sweep measures itself.
_SWEPT_POOL_CHECKS = {check: traits for check, traits in _POOL_CHECKS.items() if not traits.plans}

def _pool_check_argument(check, traits):
    """A check of `_SWEPT_POOL_CHECKS` as the listing of them gives it.

    "<check>|[cells]": its key, by which the tests' program counts its
    shortfalls too, and whether it reads the cells, as a sweep's table
    program's `--pool-check` names a check (`ledare/sweep/render.rs`'s
    `PoolCheck`).
    """
    return "%s|%s" % (
        check,
        "cells" if traits.cells else "",
    )

def _listed_readings(pdk_info, circuit_only = False):
    """The readings that a PDK's list reads of its layout pools.

    Of each `pool_check` tool of the list that reads the electromigration
    pool, its `readings`, in `_POOL_CHECKS`' order; none of an unimplemented entry,
    which no tool reads, nor where the PDK lists no electromigration pool.
    When `circuit_only` is True (a target without a layout), skips entries
    whose check or tool does not support `circuit_mode`, matching
    `signoff_reports`. What a block's readings action writes (`_pool_readings`).

    Args:
      pdk_info: The process's `PdkInfo` provider.
      circuit_only: Whether to keep only `circuit_mode` checks.

    Returns:
      A list of `_POOL_CHECKS`' keys.
    """
    listed_pools = {pool.kind: True for pool in pdk_info.pools}
    if "electromigration" not in listed_pools:
        return []
    needed = {}
    for entry in pdk_info.checks:
        if entry.kind == "tool" and entry.tool.shape == "pool_check" and "electromigration" in entry.tool.reads_pools:
            if circuit_only and not (entry.circuit_mode and entry.tool.circuit_mode):
                continue
            needed[entry.tool.readings] = True
    return [check for check in _POOL_CHECKS if check in needed]

def _pool_checks_listing_impl(ctx):
    checks = "".join([
        "    %r,\n" % _pool_check_argument(check, traits)
        for check, traits in _SWEPT_POOL_CHECKS.items()
    ])
    readings = "".join([
        "    %r: (%s),\n" % (name, "".join(["%r, " % check for check in _listed_readings(target[PdkInfo])]))
        for name, target in sorted(ctx.attr.pdks.items())
    ])
    ctx.actions.write(ctx.outputs.out, """\
# Generated from POOL_CHECK_SPECS in ledare/pdk_checks.bzl; edit it there.

# Each check that reads the electromigration check's pool beside it and
# plans none of it, "<check>|[cells]".
POOL_CHECKS: tuple[str, ...] = (
%s)

# Of each PDK of the listing's, by its name, the readings that its list reads
# of its layout pools, which a block's readings action writes.
POOL_READINGS: dict[str, tuple[str, ...]] = {
%s}
""" % (checks, readings))
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

# The checks that read the electromigration check's pool beside it
# (`_SWEPT_POOL_CHECKS`), and of each of `pdks` the readings that its list
# reads (`_listed_readings`), as Python constants, `<name>.py`, so that a test
# that names each copies none of them
# (framework_tests/private/python_baselines.py).
pool_checks_listing = rule(
    implementation = _pool_checks_listing_impl,
    attrs = {
        # The PDKs whose readings to list, by their names.
        "pdks": attr.string_keyed_label_dict(providers = [PdkInfo]),
    },
    outputs = {"out": "%{name}.py"},
)

def _pool_readings_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    found = drawn_or_circuit(ctx.label, info, ctx.attr.layout, ctx.attr.circuit)
    layout = found.drawn
    pdk = found.pdk
    pdk_info = info.pdks[pdk]

    empty = [
        DefaultInfo(files = depset()),
        LedareReadingsInfo(
            files = {},
            results = struct(pool = []),
        ),
    ]
    pool = listed_pool(pdk_info, "electromigration")
    if not pool:
        return empty

    circuit_only = ctx.attr.circuit != None

    # The readings that the PDK's listed tools read of its pools (only
    # `circuit_mode` tools for a target without a layout).
    checks = _listed_readings(pdk_info, circuit_only = circuit_only)
    if not checks:
        return empty

    pool_answers_files = ctx.attr.pool_answers[DefaultInfo].files.to_list()
    if len(pool_answers_files) != 1:
        fail("%s: `pool_answers` must produce one .binpb file, got %d" % (ctx.label, len(pool_answers_files)))
    if not pool_answers_files[0].basename.endswith(".binpb"):
        fail("%s: `pool_answers` must produce a .binpb file, got %s" % (ctx.label, pool_answers_files[0].basename))
    pool_answers = pool_answers_files[0]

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

    simulations = ctx.attr.simulations[SimulationsInfo]

    # What the pool was planned of, as its planner is given it, by which the
    # program binds it (`PoolIdentity`): the PDK's files and the block's, and
    # the pool's answers; and the pool (`pool_readings_arguments`, which a
    # fixture's readings share).
    extra = struct(
        args = children.args + (["--circuit-only"] if circuit_only else []),
        files = children.files,
    )
    given = pool_readings_arguments(
        info.block,
        pdk,
        signoff_pdk_files(pdk_info) + signoff_block_files(info, layout, pdk) +
        [("--declarations", found) for found in declarations] +
        [("--pool-answers", pool_answers)],
        simulations,
        files,
        extra = extra,
    )
    single_cpu_action(
        ctx,
        runner = pool.readings_program,
        args = given.args,
        inputs = given.inputs,
        outputs = files.values(),
        mnemonic = "LedarePoolReadings",
        progress_message = "Reading the pool of %{label}",
        # The program maps one session's plots at a time, names each
        # activity's period in its plot's rows and copies none (`Stored`),
        # and spools the encoded records of `currents`, `cycled_voltages`,
        # and `channels` to anonymous temporary files beside its outputs
        # before streaming them into each check's file (DC-only sequences
        # and per-entry bookkeeping stay in memory): peak RSS was 12.0 MB at
        # most over the 282 pools (StrongARM's four tracks on sky130A,
        # 2026-12-03), where it was 13,204 kB on StrongARM on gf180mcuD when it
        # spooled the periods' waveforms and 260,780 kB before spooling. Of
        # a period that names its plot's rows it allocates no waveform
        # (pool_readings_memory_test: 64 KB at most at one condition and
        # 108 KB at 25, of transients of 6.08 MB); a period that falls back
        # to a `Cycled` it reads whole and copies into its record, as before
        # (no pool of this repository has one). It reads each stored entry's result once, and a group's
        # logical entries share one stored entry: StrongARM's 450 are 90.
        # The 2,376 readings files of the repository's blocks and sweeps are
        # 20.3 MB in all, where they were 1,296 MB.
        memory = 512,
    )
    return [
        DefaultInfo(files = depset(files.values())),
        LedareReadingsInfo(
            files = files,
            results = struct(
                pool = simulations.results,
            ),
        ),
    ]

# The readings of a block's pool, `<prefix>_<check>_readings.binpb` of each
# that a tool of the PDK's list reads (all 9 where it lists every pool check
# implemented, none of a check that it lists unimplemented; empty with no
# action where the PDK lists no `electromigration` pool or no tool reading
# it): one action
# (ledare/toolbox/signoff/pools/pool_readings.rs, the program that the PDK's
# electromigration pool's entry names, `readings_program`, the toolbox's, one
# for every block and PDK, which carries no block's code) that builds the
# hooks of the block's spec of data from its
# hooks' file with the runner's crate `spec_fixtures`, of its parameters and
# requirements on the process, from its LedareBlockInfo, and of the circuit
# that the layout action drew, from the layout's LedareLayoutInfo, reads
# the pool (`simulations`) at the conditions of the use that the pool's
# planning finds at the limits of the pool's programs' answers
# (`pool_answers`), and writes what each check reads, its children too where it
# reads them. Bazel keys each check's report action on its file's bytes
# alone of what the spec and the pool give, so that an edit of the block's
# spec or the pool's programs that leaves a check's file the same reruns
# nothing of that check.
_pool_readings = rule(
    implementation = _pool_readings_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # The block's `name_<pdk>_schematic_circuit`, in the place of
        # `layout`, of a target without a layout, whose pools
        # were planned from it (`drawn_or_circuit`).
        "circuit": attr.label(providers = [LedareCircuitInfo]),
        # The block's `name_<pdk>_layout`, or with `circuit` none.
        "layout": attr.label(providers = [LedareLayoutInfo]),
        # The PDK's answers file of the pool's programs, the block's own,
        # compiled from what it takes of the estimates that the pool's
        # planning reads (`_planned_answers`). Uses `allow_files = True` so
        # both a direct source `.binpb` file and an empty `_planned_answers`
        # target (when no layout pool is listed) analyse cleanly; the listed
        # path enforces exactly one `.binpb` file.
        "pool_answers": attr.label(mandatory = True, allow_files = True),
        # The files' prefix, `name_<pdk>`.
        "prefix": attr.string(mandatory = True),
        # The block's `name_<pdk>_schematic_circuit`, whose declarations
        # (`name_<pdk>_declarations.binpb`) the program reads of a block
        # that places children.
        "schematic_circuit": attr.label(providers = [_SchematicCircuitInfo]),
        # The block's `name_<pdk>_electromigration_simulations`.
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)

def _resolved_readings_impl(ctx):
    given = ctx.attr.readings[LedareReadingsInfo]
    resolver = ctx.attr._resolver[DefaultInfo].files_to_run
    simulations = struct(results = given.results.pool)
    files = []
    for check, stored in given.files.items():
        resolved = ctx.actions.declare_file("%s/%s" % (ctx.label.name, stored.basename))
        resolved_readings_action(
            ctx,
            resolver,
            stored,
            resolved,
            simulations,
            hot_carriers = getattr(_POOL_CHECKS[check], "hot_carriers", False),
        )
        files.append(resolved)
    return [DefaultInfo(files = depset(files))]

# A block's pool's readings, each check's file of `readings`
# (`_pool_readings`), with each period that names its plot's rows held
# whole, `<name>/<file>`, as the readings action wrote them before periods
# named their rows (`resolved_readings_action`), of the results directories
# that the readings action took, for the framework's tests that hold them to
# the bytes that the Python wrote.
_resolved_readings = rule(
    implementation = _resolved_readings_impl,
    attrs = {
        "readings": attr.label(mandatory = True, providers = [LedareReadingsInfo]),
        "_resolver": attr.label(
            default = "//ledare/signoff:resolved_readings",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _planned_answers_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    pdk_info = info.pdks[pdk]
    if not pdk_info.pools:
        return [DefaultInfo(files = depset())]
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")

    # The pools' planning reads the estimates that their entries list.
    pool_answers_action(
        ctx,
        out,
        descriptor = pdk_info.descriptor,
        planned = planned_estimate_files(pdk_info),
        taken = info.estimates[pdk]["planned"],
    )
    return [DefaultInfo(files = depset([out]))]

# The pools' answers (ledare/pool_answers.bzl): the PDK's descriptor's
# sign-off figures filled from the estimates that the PDK's pool entries list
# (`planned_estimate_files`), as the block takes them, `<name>.binpb`, the
# block's own, which an action
# compiles from its extraction's file of what it takes of those estimates,
# without why (`planned` of `ESTIMATE_KINDS` in ledare/listing.bzl), so that
# a block's decline or override of a column that planning reads reaches the
# pool's actions, and of a check's figure alone none of them
# (decisions/pdks_and_tools.md, "A check's figure that the PDK leaves out is
# filled from Ledare's estimate ..."). Every block compiles its own, of an
# empty file where it takes none, whose bytes are the PDK's shared file's:
# a rule can't read the extraction's file when it chooses, and choosing by
# whether the block has exceptions would rerun its pools when it gained its
# first, so neither a path nor a byte of what its pools read depends on it.
# The pools' answers, `name_<pdk>_pool_answers`; the sign-off reports fill
# the electromigration check's configuration themselves, by its tool's
# `block_filler` (`signoff_reports`, ledare/signoff_reports.bzl).
_planned_answers = rule(
    implementation = _planned_answers_impl,
    attrs = dict(POOL_ANSWERS_TOOL_ATTR, **{
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
    }),
)

def _block_answers(name, block, pdk):
    """The block's pools' answers on `pdk`, `name` (`_planned_answers`).

    Args:
      name: The target.
      block: The block's `name`.
      pdk: The process.
    """
    _planned_answers(
        name = name,
        testonly = True,
        block = block,
        pdk = pdk,
        tags = ["manual"],
        visibility = _private(),
    )

def _estimate_reasons(ctx, info, pdks, reader, path = None):
    """What a test or a table reads of what the block takes of the estimates.

    Of those that `reader` (`signoff`, `spec`, or `table`) reads:
    `--estimates=<pdk>|<path>` of each of `pdks` on which the target's
    extraction has a file of them, with why and, of a check's figures, the
    target's figures (`EstimateReasons`), which a target without an exceptions
    file has none of; and those files.

    Args:
      ctx: The rule's context.
      info: The block's LedareBlockInfo.
      pdks: The processes whose reports the test or the table reads.
      reader: The reader.
      path: How a file is named, by default its path in the runfiles.

    Returns:
      A struct of `args` and `files`.
    """
    args = []
    files = []
    for pdk in pdks:
        found = info.estimate_reasons.get(pdk, {}).get(reader)
        if found:
            args.append("--estimates=%s|%s" % (pdk, path(found) if path else _rlocationpath(ctx, found)))
            files.append(found)
    return struct(args = args, files = files)

def _layout_checks(name, block, pdk, test_tags = [], undrawable = False, base_baselines = None, child_baselines = None, visibility = None):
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
    names and the programs' dependencies. The tests only read their reports,
    so they are small. See `ledare_block` for each test.

    Args:
      name: The targets' prefix, `<block>_<pdk>`, as `_layout_targets`'s,
        which makes the layout and its extraction.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      pdk: The process, one of the block's.
      test_tags: What its tests are tagged beside their checks' tags
        (`_block_checks`).
      undrawable: Whether the variant's layout cannot be drawn by design
        (`_block_checks`' `undrawable`), tagging its layout-reading
        simulation pools `no-pool-gate` beside `manual` so `pool_gate`
        skips them.
      base_baselines: For a variant, its base block's
        `<base>_<pdk>_child_baselines` target; None for a block.
      child_baselines: Dict from directly declared child field to that child's
        `<child>_<pdk>_child_baselines` target.
      visibility: Visibility for `signoff_reports` and `signoff_arguments`,
        matching the block's visibility (`cells_visibility`) when given.
    """

    # Private to the package, as the layout's targets are (`_layout_targets`);
    # sign-off reports and arguments take the block's visibility so parents in
    # other packages or repositories can depend on them through
    # `<name>_<pdk>_child_baselines`.
    private = _private()
    reports_visibility = visibility if visibility != None else private
    layout = ":" + name + "_layout"
    extraction = ":" + name + "_extraction"
    readings = name + "_electromigration_readings"
    pool_tags = ["manual", "no-pool-gate"] if undrawable else ["manual"]

    # The block's sign-off reports on the PDK: a run of each tool that the
    # PDK's list names, DRC's two actions, the sign-off program's of the
    # hazards that read the cells and the circuit that the layout action
    # drew, the tap distance and the well bias among them (ledare/signoff),
    # and each check that reads the electromigration check's pool below,
    # each writing its report under the name that its own target gave it
    # before (`signoff_reports`, ledare/signoff_reports.bzl). Not manual but
    # of a sweep's variant, so that `--output_groups=<key>` of a wildcard
    # builds that key's runs.
    reports = ":" + name + "_signoff_reports"
    signoff_reports(
        name = name + "_signoff_reports",
        testonly = True,
        block = block,
        layout = layout,
        pool_answers = ":%s_pool_answers" % name,
        prefix = name,
        readings = ":" + readings,
        schematic_circuit = ":%s_schematic_circuit" % name,
        tags = test_tags,
        visibility = reports_visibility,
    )

    # The block's sign-off test on the PDK (`//ledare/signoff/judge`): judges
    # every entry of the PDK's check list (`PdkInfo.list`) in list order
    # against `name_<pdk>_signoff_reports`, writing one JUnit case per entry
    # and honouring `--test_filter=<key>`.
    signoff = name + "_signoff"
    signoff_args_extra = {}
    if base_baselines != None:
        signoff_args_extra["base_baselines"] = base_baselines
    if child_baselines:
        signoff_args_extra["child_baselines"] = child_baselines
    signoff_arguments(
        name = signoff + "_arguments",
        testonly = True,
        block = block,
        reports = reports,
        tags = ["manual"],
        visibility = reports_visibility,
        **signoff_args_extra
    )
    _layout_check_test(
        "signoff",
        name = signoff,
        size = "small",
        args = ["@$(rlocationpath :" + signoff + "_arguments)"],
        data = [":" + signoff + "_arguments"],
        tags = test_tags,
        visibility = _package_default(),
    )

    # The mirror images of nets must have the same parasitics, and the
    # members of matched groups what their levels ask for; see
    # ledare/signoff/symmetry/mirror.py. The pool's planner, the readings'
    # program and the report's are three programs, each one for every
    # block and PDK, in Rust, which carry none of the block's code
    # (proposals/done/measurement_api.md, step 7): the pool runs the planner, the
    # readings and the report the others.
    symmetry = name + "_symmetry"
    pool = symmetry + "_simulations"
    symmetry_pool(
        name = pool,
        testonly = True,
        block = block,
        layout = layout,
        extraction = extraction,
        tags = pool_tags,
        visibility = private,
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
    )

    # The readings as their action writes them, for the framework's tests
    # that hold them to the recorded bytes of the Python's
    # (framework_tests/private/python_baselines.py).
    native.alias(
        name = symmetry + "_readings_baseline",
        testonly = True,
        actual = ":" + symmetry + "_readings",
        tags = ["manual"],
        visibility = [Label("//framework_tests/private:__pkg__")] + _private(),
    )
    _symmetry_report(
        name = symmetry + "_report",
        testonly = True,
        extraction = extraction,
        layout = layout,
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
        tags = test_tags,
        visibility = _package_default(),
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
        index = ":" + name + "_matching_index",
        test_tags = test_tags,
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
    # that only its readers load, ..."). Each is a run of the block's
    # sign-off reports, above.
    pool = electromigration_pool_name(name)

    # The PDK's answers file of the pool's programs, of the estimates that
    # the pool's planning reads as the block takes them
    # (`_planned_answers`); the sign-off reports compile the
    # electromigration check's own.
    _block_answers(name + "_pool_answers", block, pdk)

    # Planned by the electromigration check's planner, a Rust program apart
    # from its report's, one for every block and PDK
    # (`electromigration_simulations`).
    electromigration_pool(
        name = pool,
        testonly = True,
        answers = ":%s_pool_answers" % name,
        block = block,
        layout = layout,
        tags = pool_tags,
        visibility = private,
    )

    # What each check that reads the pool reads of it and of the block's spec,
    # one file for each (`_pool_readings`), by the readings' Rust program, one
    # for every block and PDK.
    _pool_readings(
        name = readings,
        testonly = True,
        block = block,
        layout = layout,
        pool_answers = ":%s_pool_answers" % name,
        prefix = name,
        schematic_circuit = ":%s_schematic_circuit" % name,
        simulations = ":" + pool,
        tags = ["manual"],
        visibility = private,
    )

    # The pool's readings as its actions write them, each period held whole,
    # as the actions wrote them before periods named their plots' rows, for
    # the framework's tests that hold them to the recorded bytes of the
    # Python's (framework_tests/private/python_baselines.py).
    _resolved_readings(
        name = readings + "_baseline",
        testonly = True,
        readings = ":" + readings,
        tags = ["manual"],
        visibility = [Label("//framework_tests/private:__pkg__")] + _private(),
    )

# The checks of `_POOL_CHECKS` that read no drawn cells, which a target
# without a layout runs on its circuit alone (`_circuit_checks`):
# those whose traits state `cells = False`, but the one that plans the pool,
# whose own report reads the cells.
_CIRCUIT_POOL_CHECKS = {check: traits for check, traits in _SWEPT_POOL_CHECKS.items() if not traits.cells}

# The keys of a PDK's list that a sweep tabulates, an entry of each of its
# variants' (`_sweep_key_entry_test`), named when its BUILD file loads, as
# its entries are targets: the keys that the toolbox's tools answer, which
# are today's, every key of the sign-off but Ledare's invariants
# (`INVARIANT_CHECKS`), whose reports are entries of their own. Which run of
# a variant's sign-off reports answers each, and so which field of the
# sweep's record its report fills, the PDK's list decides at analysis; a key
# that it doesn't list, or lists as unimplemented, is a status entry, no
# report (docs/proposals/done/pdk_packages.md, "Sweeps").
_SWEPT_KEYS = [
    "antenna",
    "butted_taps",
    "contact_coverage",
    "device_sizes",
    "diode_bias",
    "drc",
    "electromigration",
    "guard_rings",
    "high_voltage_wells",
    "hot_carriers",
    "matched_cuts",
    "mos_capacitor_area",
    "narrow_poly",
    "poly_currents",
    "preferred_resistor_currents",
    "redundant_cuts",
    "resistor_currents",
    "routing_over_resistors",
    "source_tap_distance",
    "speed_critical_fanout",
    "tap_contacts",
    "tap_distance",
    "u_shaped_diffusion",
    "voltages",
    "well_bias",
]

# Of `_SWEPT_KEYS`, those that a circuit alone may answer, which a sweep
# without layout tabulates (`_circuit_checks`): every key but DRC's,
# whose decks read a layout, and those of the checks of `_POOL_CHECKS` that
# read the drawn cells or plan the pool, whose reports read the cells; a
# key of these that the PDK's tool answers only of a layout is a status
# entry, `not_run`.
_CIRCUIT_KEYS = [
    key
    for key in _SWEPT_KEYS
    if key not in ("antenna", "drc") and not (key in _POOL_CHECKS and (_POOL_CHECKS[key].cells or _POOL_CHECKS[key].plans))
]

def _circuit_checks(name, block, pdk, test_tags = [], visibility = None):
    """The circuit-only sign-off of a target without a layout.

    Of a block without a layout, and of a variant or a sweep's variant
    without one (`ledare_variant`'s and `ledare_sweep`'s `layout = False`;
    proposals/done/bazel_sweeps.md, the lead's decision 11, which gave it to
    a sweep's variants first), each a report of the circuit from the schematic
    alone, `name_schematic_circuit`, which no layout action draws, a run of
    the circuit's sign-off reports, `name_circuit_signoff_reports`
    (`signoff_reports` of a circuit): the circuit's sign-off,
    `name_circuit_signoff_report.binpb`, the sign-off program's `circuit`;
    and each check that reads the electromigration check's pool beside it
    and no drawn cells (`_CIRCUIT_POOL_CHECKS`), its report and its test as
    `_layout_checks` makes them, of the pool planned from that circuit, and
    its readings, as
    `_layout_checks` makes them of the circuit that a layout drew. Not the
    checks that read the cells, the electromigration check's own report
    among them, nor DRC, LVS, extraction, symmetry or matching, which read
    a layout. The names are `_layout_checks`', of the targets that it
    makes, but the circuit's sign-off, which is a report of other checks
    than `name_signoff_report.binpb`'s.

    Args:
      name: The targets' prefix, `<target>_<pdk>`.
      block: The target's `name`, which returns its LedareBlockInfo.
      pdk: The process.
      test_tags: What its tests are tagged beside their checks' tags
        (`_block_checks`): `manual`, of a sweep's variant.
      visibility: Visibility for `signoff_reports` and `signoff_arguments`,
        matching the block's visibility (`cells_visibility`) when given.
    """
    private = _private()
    reports_visibility = visibility if visibility != None else private
    circuit = ":" + name + "_schematic_circuit"
    readings = name + "_electromigration_readings"
    reports = ":" + name + "_circuit_signoff_reports"
    signoff_reports(
        name = name + "_circuit_signoff_reports",
        testonly = True,
        block = block,
        circuit = circuit,
        pool_answers = ":%s_pool_answers" % name,
        prefix = name,
        readings = ":" + readings,
        tags = ["manual"],
        visibility = reports_visibility,
    )
    pools = dict(
        testonly = True,
        answers = ":%s_pool_answers" % name,
        block = block,
        circuit = circuit,
        tags = ["manual"],
        visibility = private,
    )
    _block_answers(name + "_pool_answers", block, pdk)
    electromigration_pool(name = electromigration_pool_name(name), **pools)
    _pool_readings(
        name = readings,
        testonly = True,
        block = block,
        circuit = circuit,
        pool_answers = ":%s_pool_answers" % name,
        prefix = name,
        schematic_circuit = circuit,
        simulations = ":" + electromigration_pool_name(name),
        tags = ["manual"],
        visibility = private,
    )
    circuit_signoff = name + "_circuit_signoff"
    signoff_arguments(
        name = circuit_signoff + "_arguments",
        testonly = True,
        block = block,
        reports = reports,
        tags = ["manual"],
        visibility = reports_visibility,
    )
    _layout_check_test(
        "signoff",
        name = circuit_signoff,
        size = "small",
        args = ["@$(rlocationpath :" + circuit_signoff + "_arguments)"],
        data = [":" + circuit_signoff + "_arguments"],
        tags = test_tags,
        visibility = _package_default(),
    )

def _signoff_baselines_and_tree(name, block, pdk, draws, base_baselines, child_baselines, cells_visibility):
    """Declares `<name>_<pdk>_child_baselines` and `<name>_<pdk>_signoff_tree`."""
    prefix = name + "_" + pdk
    baselines_target = prefix + "_child_baselines"
    _child_baselines(
        name = baselines_target,
        testonly = True,
        arguments = ":%s_%s" % (prefix, "signoff_arguments" if draws else "circuit_signoff_arguments"),
        base = base_baselines,
        block = block,
        children = child_baselines,
        pdk = pdk,
        reports = ":%s_signoff_reports" % prefix if draws else None,
        tags = ["manual"],
        visibility = cells_visibility,
    )
    tree = prefix + "_signoff_tree"
    signoff_tree_arguments(
        name = tree + "_arguments",
        testonly = True,
        baselines = ":" + baselines_target,
        tags = ["manual"],
        visibility = _private(),
    )
    _reading_test(
        name = tree,
        size = "small",
        args = ["@$(rlocationpath :%s_arguments)" % tree],
        data = [":%s_arguments" % tree],
        program = Label("//ledare/signoff/judge"),
        tags = ["manual"],
        visibility = _package_default(),
    )

def _drawn_golden_arguments(ctx, info):
    """The arguments of a block's own golden test, which reads its layouts.

    Each of `ctx.attr.layouts` is the block's `name_<pdk>_layout` on one of
    `ctx.attr.processes`, in their order, whose Drawing, cells and circuit
    the test reads rather than drawing the layout itself, with the process's
    descriptor, whose MOSFET classes the cells' fingers are held to.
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
        for flag, file in (
            ("--drawing", layout.drawing),
            ("--cells", layout.cells),
            ("--circuit", layout.circuit),
            ("--pdk-descriptor", info.pdks[layout.pdk].descriptor),
        ):
            args.append("%s=%s=%s" % (flag, layout.pdk, _rlocationpath(ctx, file)))
            files.append(file)
    return struct(args = args, files = files)

def _check_golden_source(ctx, file):
    """Fail unless the golden file is the source file that `--update` writes.

    The test reads `golden` and `--update` writes `source`, the path in the
    workspace, so they must be one file: a source file of the test's
    repository at `source`. A generated file, or another source file, would
    have the test read one file while `--update` wrote another.

    Args:
      ctx: The rule's context.
      file: The golden file, `ctx.file.golden`.
    """
    owner = file.owner
    path = owner.package + "/" + owner.name if owner.package else owner.name
    if file.is_source and owner.repo_name == ctx.label.repo_name and path == ctx.attr.source:
        return
    found = "the source file %s" % owner if file.is_source else "a file that %s generates" % owner
    fail("%s: the golden file must be the source file %s, which `--update` writes, not %s" % (
        ctx.label,
        ctx.attr.source,
        found,
    ))

def _workspace_path(label):
    """The path of a source file's label from its repository's root.

    `<package>/<name>`, or `<name>` alone of a file of the root package,
    whose package is "": the path that a program that `bazel run` runs
    joins to the workspace it runs in, which a leading `/` would leave
    (`<block>_stick_edit`'s `--source`).

    Args:
      label: The file's Label.

    Returns:
      The path, relative.
    """
    return label.package + "/" + label.name if label.package else label.name

def _repository_arguments(label):
    """`--repository=<name>` of a block of a repository other than the main one.

    A program that writes a block's source file, `--update` of a golden test
    or the stick edit's `--in-place`, joins its path to the workspace that
    `bazel run` runs in, the main repository's, where another module's
    sources aren't: given the repository, it refuses rather than write
    another file there. None for the main repository's, so that their
    arguments are as they were.

    Args:
      label: A label of the block's package.

    Returns:
      The arguments, a list of one or none.
    """
    return ["--repository=" + label.repo_name] if label.repo_name else []

def _golden_arguments_impl(ctx):
    if ctx.file.golden:
        _check_golden_source(ctx, ctx.file.golden)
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
        ] + _repository_arguments(ctx.label) + drawn.args + golden_args)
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
    pdk_manifest_args = []
    pdk_runfiles = []
    for pdk in ctx.attr.processes:
        pdk_info = info.pdks[pdk]
        pdk_manifest_args.append("--pdk-manifest=%s=%s" % (pdk, _rlocationpath(ctx, pdk_info.runfiles_manifest)))
        pdk_runfiles.extend([pdk_info.runfiles_manifest, pdk_info.descriptor])
    check_layout(info)
    rlocation = lambda file: _rlocationpath(ctx, file)
    own = _drawer_reference(info, rlocation)
    placed = _child_layout_arguments(info.children, rlocation, processes = ctx.attr.processes)
    out = _arguments_file(ctx, [
        "--layout=" + own.reference,
        "--source=" + ctx.attr.source,
        "--target=" + ctx.attr.target,
    ] + _repository_arguments(ctx.label) + [
        "--parameters-file=%s=%s" % (pdk, _rlocationpath(ctx, file))
        for pdk, file in files.items()
    ] + pdk_manifest_args + ["--changes=" + change for change in ctx.attr.changes] + placed.args + golden_args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + files.values() + pdk_runfiles + golden + own.files + placed.files).merge_all(own.runfiles + placed.runfiles),
    )]

# A golden test's arguments, a file of them, one a line, which the test
# reads (`@` and its path in the runfiles; see
# ledare/layout/block_golden.py and ledare/layout/golden/block_golden.rs):
# of a block's own golden, the Drawing,
# cells and circuit that its layout action wrote on each process, from the
# layouts' LedareLayoutInfo, and the process's descriptor; of another, the
# layout and the parameters on each process, from `block`'s LedareBlockInfo, and
# the changes. And the golden file and the test's label. With the files in its
# runfiles.
_golden_arguments = rule(
    implementation = _golden_arguments_impl,
    attrs = {
        # A block's or a variant's `name` (`name_library` for an
        # unfinished block, or for one without a spec).
        "block": attr.label(mandatory = True),
        "changes": attr.string_list(),
        # The golden file, which `--update` writes: a source file of the
        # package, empty where it is new. Every test's macro gives it; a
        # test of the rule's own may give none.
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
        name.txtpb); may include a subdirectory. The file must exist, as
        the test names it: create a new one empty (`touch`), and
        `--update` writes it.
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
    arguments = name + "_arguments"
    _golden_arguments(
        name = arguments,
        testonly = True,
        block = block,
        processes = processes,
        golden = golden_file,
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
        ],
        tags = ["layout_golden"],
    )

def _test_label(name):
    """The label of the calling package's target `name`, as a golden names it.

    `//<package>:<name>` of the main repository's, as it always was, and
    the canonical label of another module's, whose golden test's `--update`
    names it where it refuses.
    """
    label = native.package_relative_label(name)
    return str(label) if label.repo_name else "//%s:%s" % (label.package, label.name)

def _block_golden_test(name, block, prefix, processes, golden, golden_spdx, size):
    """A block's own golden test, `name`, which reads its layouts.

    The block's layout action on each process, `<prefix>_<pdk>_layout`, has
    drawn the layout from its parameters there and written its Drawing,
    which gives the process's entry, and the cells and the circuit, in which
    the test recognises the fingers. The test is a Rust program's,
    //ledare/layout/golden:block_golden (block_golden.rs), which reads them
    as block_golden.py's `--drawing` half did, and takes its arguments and
    the golden tests' flags. So the test draws nothing, and needs neither the
    block's code nor Python, and of a PDK its descriptor alone. A rule,
    `name_arguments`, writes its arguments from the layouts' LedareLayoutInfo.
    It is tagged `layout_golden`, as `layout_golden_test` tags the others, for
    `golden_update`.

    Args:
      name: The test, `<block>_layout_golden`.
      block: The block's `name` (`name_library` for an unfinished
        block, or for one without a spec), which returns its
        LedareBlockInfo.
      prefix: The prefix of the layouts' targets, the block's name.
      processes: The block's processes, in the order of its entries.
      golden: The golden file, a Label of a file of the package that
        exists, empty where it is new, which `--update` writes.
      golden_spdx: The optional label of its SPDX notice.
      size: The test's size.
    """
    arguments = name + "_arguments"
    _golden_arguments(
        name = arguments,
        testonly = True,
        block = block,
        processes = processes,
        layouts = [":%s_%s_layout" % (prefix, pdk) for pdk in processes],
        golden = golden,
        golden_spdx = golden_spdx,
        source = (golden.package + "/" if golden.package else "") + golden.name,
        target = _test_label(name),
        tags = ["manual"],
        visibility = _private(),
    )
    _reading_test(
        name = name,
        size = size,
        program = Label("//ledare/layout/golden:block_golden"),
        args = ["@$(rlocationpath :" + arguments + ")"],
        data = [":" + arguments],
        tags = ["layout_golden", "ledare_check_layout_golden"],
        visibility = _package_default(),
    )

def _children_arguments_impl(ctx):
    pdk = ctx.attr.pdk
    target = ctx.attr.block
    info = target[LedareBlockInfo]
    check_process(info, pdk)
    pdk_info = info.pdks[pdk]
    files = [info.parameters_files[pdk], pdk_info.runfiles_manifest, pdk_info.descriptor]
    args = [
        "--block=" + info.block,
        "--generator=" + _rlocationpath(ctx, info.generator),
        "--pdk-manifest=" + _rlocationpath(ctx, pdk_info.runfiles_manifest),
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

def _children_test(name, block, pdk, spec_libraries = [], test_tags = []):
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
      test_tags: What the test is tagged beside its check's tag
        (`_block_checks`).
    """
    arguments = name + "_arguments"
    _children_arguments(
        name = arguments,
        testonly = True,
        block = block,
        pdk = pdk,
        tags = ["manual"],
        visibility = _private(),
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
        ] + spec_libraries,
        tags = test_tags,
        visibility = _package_default(),
    )

def _pdk_descriptor_file_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    descriptor = info.pdks[pdk].descriptor
    return [DefaultInfo(
        files = depset([descriptor]),
        data_runfiles = ctx.runfiles(files = [descriptor]),
    )]

_pdk_descriptor_file = rule(
    implementation = _pdk_descriptor_file_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "pdk": attr.string(mandatory = True),
    },
)

def _block_checks(
        name,
        block,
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
        layout_file = None,
        spec = True,
        unsimulated = {},
        drawn_schematic = False,
        raw_parameters_files = {},
        raw_requirements_files = {},
        manual = False,
        testonly = None,
        stages = DEFAULT_STAGES,
        tests = [],
        swept = False,
        undrawable = False,
        base = None,
        children = {},
        child_forms = {},
        interface_declarations = {},
        pex = "full"):
    """Every check of a block, its sweep and its description.

    And its parameters in binary and its circuit from its schematic alone,
    for programs outside Python, which no check reads. Each is made from
    the block's target, `block`. Rules build each check's actions, and the
    description, from the block's LedareBlockInfo, and the layout's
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
      processes: The block's processes.
      layout: Whether the target has a layout, which decides whether the
        layout's targets, and those of the spec after it, exist, or, of
        one without, the circuit-only sign-off (`_circuit_checks`). A
        block's BUILD file states it (`layout`); a variant in another
        package can't read its block's there, so a variant states its own
        (`layout`), False of a block with a layout or without, which the
        variant's parameters and requirements check against the block's
        LedareBlockInfo where it is True.
      golden: The golden file, a Label of a file of the package, or None to
        omit `name_layout_golden`.
      golden_spdx: The optional label of its SPDX notice.
      size: The size of the layout's golden test, as `ledare_block`'s
        `size` says.
      shard_count: The spec checks' shards, each an action.
      unfinished: Processes declared unfinished via `exceptions`, which
        its GDS there fails to build naming `exceptions`.
      exceptions: The target's `exceptions` as its BUILD file writes it
        (`_exceptions_text`), or None.
      visibility: The description's: the block's, or for a block
        that isn't finished, `name_library`'s.
      cells_visibility: `name_cells`'s, the block's `name`'s, which the
        blocks that may name it as a child see.
      layout_file: The Label of the block's stick diagram or procedural
        layout (`layout`), which `name_check_imports_test` holds the
        programs of its checks to carry none of, nor what draws, by the
        file's own short path, which is another module's in its
        repository's (`../<repository>/...`); None for a variant, which
        can't know its block's, and for a block without a layout.
      spec: Whether the block has a spec, without which it has no spec
        checks.
      unsimulated: What the block's spec checks leave out, and why, which
        its qualification table says, and which its GDS fails to build
        with.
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
      manual: Whether the target is a variant that a sweep made, whose
        tests are tagged `manual`, so that `bazel test //...` and every
        other wildcard skips them and each runs by its label alone, and
        which declares no suite of a check, `name_<check>_tests`, as its
        sweep's entries select its reports (`ledare_sweep`).
      testonly: True where its targets are `testonly`, a sweep's variant's
        (`ledare_sweep`), every one that isn't already, with `manual`; or
        None for the package's default, a block's or another variant's.
      stages: The number of its schedule's stages, by which its spec
        checks' pools' rounds are declared: a block's own, or of a variant
        its block's, which it states, or Ledare's default.
      tests: The tests that its spec checks plan and report alone,
        `test_<name>`, or none for every test: a sweep's variant's, whose
        sweep states its `tests`; with `manual`.
      swept: Whether it is a sweep's variant, whose every target that draws
        its layout or reads its reports is `manual`, as its tests are: its
        layout's build targets, its LVS and extraction, and its tables'
        binaries, which then have no launcher, so that no wildcard builds
        them, nor `//ledare/tables:render` (decisions/blocks.md, "A sweep's
        targets are `testonly`, ..."); with `manual`.
      undrawable: Whether the simulation pools that read its drawn layout
        carry `no-pool-gate` beside `manual`, so that `pool_gate` skips
        them while leaving its spec pool before layout listed: of a test's
        sweep's variant whose layout can't be drawn (`rules_for_tests.sweep`'s
        `undrawable`), whose spec check before layout a test holds to build
        and pass all the same; with `swept` and `layout`.
      base: For a variant, the Label of its base block (`ledare_variant`'s
        `block`), from whose `<base>_block_under_test_files` its
        `name_block_under_test_files` inherits the block's children's providers;
        None for a block.
      children: Dict from child field to child target Label declared directly
        on this block or variant, used by `name_block_under_test_files`.
      child_forms: Dict from child field to stated simulation form on a
        layoutless variant (`ledare_variant`'s `child_forms`), or None/empty
        when no child forms are carried.
      interface_declarations: Optional dict mapping PDK name to a binary
        `PhysicalInterface` declarations override label.
      pex: How much of its extracted wiring its spec check after layout
        simulates (`pex_of`), by which its programs are those that
        `name_check_imports_test` holds.
    """

    # What its tests are tagged beside each one's check's tag.
    test_tags = ["manual"] if manual else []
    if swept and not manual:
        fail("%s: a sweep's variant's tests are manual" % name)
    if undrawable and not (swept and layout):
        fail("%s: only a test's sweep's variant that draws its layout states that it can't be drawn" % name)
    if not manual:
        _check_suites(name)
    if tests and not manual:
        fail("%s: only a sweep's variant checks some of its spec's tests alone" % name)

    # Whether its layout's targets exist: a target without a layout has the
    # circuit's checks alone (`_circuit_checks`).
    draws = layout

    has_child_forms = bool(child_forms)
    splice_base = base.same_package_label(block_under_test_files_name(base.name)) if (has_child_forms and base) else None
    splice_children = _children_block_under_test_files(children) if has_child_forms else None

    # Its cells on each process, for the blocks that place it. Manual: the
    # GDS of a block that no other may use fails to build, and only a
    # parent's `name` needs it.
    _block_cells(
        name = name + "_cells",
        testonly = testonly,
        block = block,
        gds = [":%s_%s_gds" % (name, pdk) for pdk in processes] if draws else [],
        tags = ["manual"],
        visibility = cells_visibility,
    )

    # Its circuits from its schematic on each process, for the blocks whose
    # schematic files place it.
    _block_circuits(
        name = name + "_schematic_circuits",
        testonly = testonly,
        block = block,
        circuits = [":%s_%s_schematic_circuit" % (name, pdk) for pdk in processes],
        visibility = cells_visibility,
    )

    # Its schematic view inputs on each process (and its children's,
    # transitively), for hierarchical inspection in parents' schematic views.
    _block_schematic_views(
        name = name + "_schematic_views",
        testonly = testonly,
        block = block,
        circuits = [":%s_%s_schematic_circuit" % (name, pdk) for pdk in processes],
        visibility = cells_visibility,
    )

    # Its `BlockUnderTest` files on each process (pre-layout and, with a
    # layout, post-layout) and its effective children's, for parents that
    # simulate a child in a stated form. Test-only, as its pools are, manual,
    # and with the block's visibility, as `name_cells` has.
    _block_under_test_files(
        name = block_under_test_files_name(name),
        testonly = True,
        block = block,
        base = base.same_package_label(block_under_test_files_name(base.name)) if base else None,
        children = _children_block_under_test_files(children),
        schematic_pools = {pdk: ":" + spec_pool_name(checks_name(name, pdk)) for pdk in processes} if spec else {},
        extracted_pools = {pdk: ":" + postlayout_pool_name(checks_name(name, pdk)) for pdk in processes} if (spec and draws) else {},
        tags = ["manual"],
        visibility = cells_visibility,
    )

    # Of a block with a spec, the libraries of its spec of data that the
    # programs that read it depend on, apart from its code
    # (`_block_libraries`).
    spec_libraries = []
    if spec:
        _block_libraries(
            name = name + "_spec_libraries",
            testonly = testonly,
            block = block,
            which = "spec",
            visibility = _private(),
        )
        spec_libraries = [":" + name + "_spec_libraries"]

    # What its children test imports of its children's specs of data, with
    # or without a spec of its own.
    _block_libraries(
        name = name + "_children_libraries",
        block = block,
        which = "children",
        testonly = True,
        visibility = _private(),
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
        visibility = _private(),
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
            testonly = testonly,
            visibility = visibility,
        )
        if spec:
            native.alias(
                name = name + "_" + pdk + "_requirements_binary",
                actual = ":" + name + "_" + pdk + "_requirements",
                testonly = testonly,
                visibility = visibility,
            )
        _schematic_circuit(
            name = schematic_circuit_name(checks_name(name, pdk)),
            testonly = testonly,
            bindings = name + "_" + pdk + "_bindings.binpb",
            block = block,
            pdk = pdk,
            circuit = name + "_" + pdk + "_schematic_circuit.binpb",
            images = name + "_" + pdk + "_net_images.binpb",
            parameters_binary = ":" + name + "_" + pdk + "_parameters_binary",
            visibility = visibility,
        )
        _parameters_view(
            name = name + "_" + pdk + "_parameters_view",
            testonly = testonly,
            block = block,
            circuit = ":" + name + "_" + pdk + "_schematic_circuit",
            parameters_binary = ":" + name + "_" + pdk + "_parameters_binary",
            pdk = pdk,
            raw_parameters_binary = ":" + name + "_" + pdk + "_parameters_file_binary" if pdk in raw_parameters_files else None,
            raw_requirements_binary = ":" + name + "_" + pdk + "_requirements_file_binary" if spec and pdk in raw_requirements_files else None,
            requirements_binary = ":" + name + "_" + pdk + "_requirements_binary" if spec else None,
            tags = ["manual"],
            visibility = visibility,
        )
        _schematic_render(
            name = name + "_" + pdk + "_schematic_render",
            testonly = testonly,
            block = block,
            circuit = ":" + name + "_" + pdk + "_schematic_circuit",
            tags = ["manual"],
            visibility = visibility,
        )
        _schematic_view(
            name = name + "_" + pdk + "_schematic_view",
            testonly = testonly,
            block = block,
            circuit = ":" + name + "_" + pdk + "_schematic_circuit",
            tags = ["manual"],
            visibility = visibility,
        )
        if spec:
            _bench_scenes(
                name = name + "_" + pdk + "_bench_scenes",
                testonly = testonly,
                block = block,
                circuit = ":" + name + "_" + pdk + "_schematic_circuit",
                pdk = pdk,
                visibility = visibility,
            )
            _bench_render(
                name = name + "_" + pdk + "_bench_render",
                testonly = testonly,
                scenes = ":" + name + "_" + pdk + "_bench_scenes",
                tags = ["manual"],
                visibility = visibility,
            )
            _bench_view(
                name = name + "_" + pdk + "_bench_view",
                testonly = testonly,
                block = block,
                circuit = ":" + name + "_" + pdk + "_schematic_circuit",
                data = name + "_" + pdk + "_bench_view.binpb",
                html = name + "_" + pdk + "_bench_view.html",
                parameters_binary = ":" + name + "_" + pdk + "_parameters_binary",
                pdk = pdk,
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
            tags = test_tags,
            visibility = _package_default(),
        )

    # That the circuit's library in Rust answers its circuit from its
    # schematic on each process as the Python does, made again by its PDK's
    # classes, as it is and scrambled (ledare/circuit/parity;
    # decisions/schematics.md, "The circuit's library is Python's and
    # Rust's, ..."), whichever language wrote it.
    circuit_answers = Label("//ledare/circuit/parity:circuit_answers")
    circuit_descriptors = {}
    for pdk in processes:
        desc_target = name + "_" + pdk + "_pdk_descriptor"
        _pdk_descriptor_file(
            name = desc_target,
            testonly = testonly,
            block = block,
            pdk = pdk,
            tags = ["manual"],
            visibility = _private(),
        )
        circuit_descriptors[pdk] = ":" + desc_target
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
        tags = test_tags,
        visibility = _package_default(),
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

    # The circuit-only sign-off's reports, of a target without a layout
    # (`_circuit_checks`), which a sweep's table reads and its own sign-off
    # table, of a layout's checks, doesn't.
    circuit_reports = []
    child_baselines_by_pdk = {}
    for pdk in processes:
        pdk_base_baselines = base.same_package_label(base.name + "_" + pdk + "_child_baselines") if base else None
        pdk_child_baselines = _children_child_baselines(children, pdk)
        child_baselines_by_pdk[pdk] = ":%s_%s_child_baselines" % (name, pdk)

        # The block places other blocks' modules only at its children's
        # parameters, which it names in its LedareBlockInfo; see
        # ledare/children.py.
        _children_test(
            name = name + "_" + pdk + "_children",
            block = block,
            pdk = pdk,
            spec_libraries = spec_libraries + [":" + name + "_children_libraries"],
            test_tags = test_tags,
        )

        # Its tested index for the matching check, with or without a
        # layout, and what its parents' matching reports read of it.
        _matching_scope_targets(
            name = name,
            block = block,
            pdk = pdk,
            draws = draws,
            base = base.same_package_label(base.name + "_" + pdk + "_matching_evidence") if base else None,
            children = _children_matching_evidence(children, pdk),
            visibility = cells_visibility,
        )

        # The layout's action, which `_layout_targets` makes below, whose
        # cells the spec check after layout reads; the check before layout
        # reads none of the layout, so that a layout that can't be drawn, or
        # that takes minutes to, holds none of it up, and leaves the tests
        # that need the drawn layout to the check after layout.
        drawn_layout = ":" + layout_name(checks_name(name, pdk)) if draws else None
        if spec:
            reports.append(_spec_check(
                name = checks_name(name, pdk),
                block = block,
                pdk = pdk,
                shard_count = shard_count,
                circuit = ":" + schematic_circuit_name(checks_name(name, pdk)),
                test_tags = test_tags,
                stages = stages,
                tests = tests,
                base_block_under_test_files = splice_base,
                child_block_under_test_files = splice_children,
            ))
            signoff_reports[pdk + "|spec"] = reports[-1]

            # Its results before layout as a page, beside its bench and spec;
            # of a block without a check after layout, its
            # `_verification_view` too, which has no results after layout to
            # show beside them. Without the layout's view: it reads none of
            # the layout, as the check that it shows doesn't, so that it
            # builds where the layout doesn't draw, and a line that needs the
            # drawn layout says so (decisions/specs.md, "A spec check before
            # layout reads none of the block's layout, ...").
            _verification_view(
                name = name + "_" + pdk + "_prelayout_verification_view",
                schematic_report = ":%s_%s_report" % (name, pdk),
                schematic_simulations = ":" + spec_pool_name(checks_name(name, pdk)),
                suffix = "_prelayout_verification_view",
                **_view_attributes(name, block, pdk, "prelayout_verification_view")
            )
            if not draws:
                native.alias(
                    name = name + "_" + pdk + "_verification_view",
                    actual = ":%s_%s_prelayout_verification_view" % (name, pdk),
                    tags = ["manual"],
                    testonly = True,
                    visibility = _package_default(),
                )
            programs.append(Label("//ledare/spec/dut:block_under_test"))
            planners.append(Label("//ledare/spec/dut:block_under_test"))
            if has_child_forms:
                programs.append(Label("//ledare/spec/dut:splice"))
                planners.append(Label("//ledare/spec/dut:splice"))
        if not draws:
            # Of a target without a layout, the checks that read no drawn
            # cells, of the circuit from its schematic alone, as below.
            # Their pools' planners and readings' program are the PDK's
            # pool entries', the toolbox's, whose own tests hold them
            # (//ledare/toolbox/signoff/pools).
            _circuit_checks(
                name = checks_name(name, pdk),
                block = block,
                pdk = pdk,
                test_tags = test_tags,
                visibility = cells_visibility,
            )
            _signoff_baselines_and_tree(
                name = name,
                block = block,
                pdk = pdk,
                draws = False,
                base_baselines = pdk_base_baselines,
                child_baselines = pdk_child_baselines,
                cells_visibility = cells_visibility,
            )
            circuit_reports.append(":%s_%s_circuit_signoff_reports" % (name, pdk))
        if not draws:
            continue

        # The symmetry check's planner, the program of its readings
        # action and its report's program, Rust programs that every block
        # shares. The layout pools' planners, readings program, and pool
        # check programs are the toolbox's, whose own `no_dependency_test`
        # suites hold them (`//ledare/toolbox/signoff/...`).
        symmetry = [
            Label("//ledare/signoff/symmetry:plan"),
            Label("//ledare/signoff/symmetry:read"),
            Label("//ledare/signoff/symmetry:symmetry_report"),
        ]
        programs += symmetry
        checking += symmetry
        _layout_targets(
            name = name + "_" + pdk,
            block = block,
            pdk = pdk,
            unfinished_exceptions = exceptions if pdk in unfinished else "",
            spec = spec,
            unsimulated = sorted(unsimulated),
            test_tags = test_tags,
            testonly = testonly,
            manual = swept,
            interface_declarations = interface_declarations.get(pdk),
        )
        _layout_checks(
            name = checks_name(name, pdk),
            block = block,
            pdk = pdk,
            test_tags = test_tags,
            undrawable = undrawable,
            base_baselines = pdk_base_baselines,
            child_baselines = pdk_child_baselines,
            visibility = cells_visibility,
        )
        _signoff_baselines_and_tree(
            name = name,
            block = block,
            pdk = pdk,
            draws = True,
            base_baselines = pdk_base_baselines,
            child_baselines = pdk_child_baselines,
            cells_visibility = cells_visibility,
        )

        # Ledare's own invariant reports (`_OWN_REPORT_CHECKS`) by their
        # targets, and every PDK-listed check's report through the block's
        # sign-off reports target (`LedareSignoffReportsInfo`).
        for check in _OWN_REPORT_CHECKS:
            signoff_reports[pdk + "|" + check] = ":%s_%s_%s_report" % (name, pdk, check)
        signoff_reports[pdk + "|signoff_reports"] = ":%s_%s_signoff_reports" % (name, pdk)

        # And the circuit that the layout drew, by which the table tells the
        # blocks that a guideline that only a spec's limit holds is of.
        signoff_reports[pdk + "|circuit"] = ":%s_%s_layout" % (name, pdk)
        if spec:
            # It passes when exactly the expectations that the block lists
            # for `postlayout` on the process fall short, so it isn't tagged
            # manual, and the block's other requirements stay checked.
            reports.append(_spec_check(
                name = checks_name(name, pdk) + "_postlayout",
                block = block,
                pdk = pdk,
                shard_count = shard_count,
                circuit = ":" + schematic_circuit_name(checks_name(name, pdk)),
                layout = drawn_layout,
                extraction = extraction_name(checks_name(name, pdk)),
                lvs = lvs_report_name(checks_name(name, pdk)),
                test_tags = test_tags,
                stages = stages,
                tests = tests,
                undrawable = undrawable,
            ))
            signoff_reports[pdk + "|postlayout"] = reports[-1]

            # Its results after layout beside those before it, as a page: the
            # verification view that a block with a layout is read by.
            _verification_view(
                name = name + "_" + pdk + "_verification_view",
                postlayout_report = ":%s_%s_postlayout_report" % (name, pdk),
                postlayout_simulations = ":" + postlayout_pool_name(checks_name(name, pdk)),
                schematic_report = ":%s_%s_report" % (name, pdk),
                schematic_simulations = ":" + spec_pool_name(checks_name(name, pdk)),
                suffix = "_verification_view",
                layout_view = ":%s_%s_gds_view" % (name, pdk),
                **_view_attributes(name, block, pdk, "verification_view")
            )
            programs.append(Label("//ledare/spec/dut:block_under_test"))
            planners.append(Label("//ledare/spec/dut:block_under_test"))
            if pex != "full":
                programs.append(Label("//ledare/spec/dut:reduce"))
                planners.append(Label("//ledare/spec/dut:reduce"))

    # Each once: a Rust program is every process's (`binary`).
    programs = list({program: None for program in programs})
    checking = list({program: None for program in checking})
    planners = list({program: None for program in planners})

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
            tags = ["ledare_check_signoff_imports"] + test_tags,
            programs = programs,
            forbidden = [signoff_pb2],
            why = "The programs of its checks that don't load a sign-off file may not depend on //ledare/pdk:signoff_py_pb2, so that a new hazard reruns none of them (decisions/pdks_and_tools.md, \"A sign-off answer is in a file that only its readers load, ...\")",
            visibility = _package_default(),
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
    drawing = [
        Label("//ledare/layout/routing/lowering"),
        Label("//ledare/layout/routing/lowering/program:lower"),
        # Nor what draws a stick diagram or a procedural layout, the
        # framework's actions' own.
        Label("//ledare/layout/stick:diagram"),
        Label("//ledare/layout/procedural:script"),
    ] if layout_file else []

    # A target without a layout has no layout check's programs, but those
    # of its circuit-only sign-off (`checking`) and its spec checks'
    # (`planners`) still build its code: the test holds those alone.
    if checking or planners:
        no_dependency_test(
            name = name + "_check_imports_test",
            size = "small",
            tags = ["ledare_check_check_imports"] + test_tags,
            programs = checking + planners,
            forbidden_pdks = ":" + name + "_facts",
            forbidden_targets = drawing + ([layout_file] if layout_file else []),
            why = "The programs of its checks, which read what its layout's action drew and draw nothing, depend on its code without its layout's (name_schematic) and on its PDK's descriptor, no PDK file nor copy of the models (decisions/blocks.md, \"A block's layout code is apart from its other code, ...\"; decisions/pdks_and_tools.md, \"DRC, LVS and extraction depend on the PDK's files that their tools read, ...\")",
            visibility = _package_default(),
        )

    if planners:
        no_dependency_test(
            name = name + "_planner_imports_test",
            size = "small",
            tags = ["ledare_check_check_imports"] + test_tags,
            programs = planners,
            forbidden_targets = [Label("@pypi//scipy")],
            why = "A spec check's program that builds the block under test carries no scipy, as the runner plans and reports, and the expectation core holds the quantiles that bound a Monte Carlo statistic, scipy's, compiled in (ledare/spec/quantiles.rs; decisions/netlists_and_simulation.md, \"A spec check's simulations and reports are rules ...\")",
            visibility = _package_default(),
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
        tags = ["ledare_check_check_imports"] + test_tags,
        actions = sorted({report: None for report in signoff_reports.values()}) + circuit_reports + [
            ":%s_%s_%s" % (name, pdk, target)
            for pdk in processes
            for target in ["schematic_circuit", "parameters_binary", "parameters_view"] + (["render", "gds_view", "view"] if draws else []) + (["requirements_binary", "bench_render"] if spec else [])
        ],
        visibility = _package_default(),
    )

    # Golden hashes of what the layout draws from the parameters on every
    # PDK, which the layout actions drew, when the target opts in via
    # `layout_golden`; see "Changing what layout code draws" in
    # docs/layout.md.
    if draws and golden:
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
        _qualification_table(name, block, reports, manual = swept)

    # What a foundry's sign-off asks of the block, check by check, on each
    # process, for every block and variant.
    _signoff_table(name, block, signoff_reports, test_tags, child_baselines = child_baselines_by_pdk, manual = swept)

    # The sign-off view's data and view per PDK (`name_<pdk>_signoff_data`,
    # `name_<pdk>_signoff_view`, manual).
    _signoff_data_targets(name, block, processes, signoff_reports, child_baselines = child_baselines_by_pdk, layout = bool(draws))

    # The combined tabbed info view per PDK (`name_<pdk>_info_view`, manual),
    # composing the block's or variant's available views in order: Schematic
    # (first and default when drawn), Parameters & Requirements, Layout, Verification,
    # and Signoff.
    _info_view_targets(
        name = name,
        block = block,
        processes = processes,
        drawn_schematic = drawn_schematic,
        layout = bool(draws),
        spec = bool(spec),
    )

def _qualification_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    reasons = _estimate_reasons(ctx, info, info.processes, "spec")
    out = _arguments_file(ctx, unsimulated_arguments(info.unsimulated) + reasons.args)
    return [DefaultInfo(
        files = depset([out]),
        runfiles = ctx.runfiles(files = [out] + reasons.files),
    )]

# The qualification table's reasons, a file of arguments, one a line, which
# its binary and its launcher read (`@` and its path in the runfiles): what
# the block's spec checks leave out, and why (`--unsimulated`), which the
# reports don't say, as their actions get the kinds alone; and, on each of
# its processes, its extraction's file of what it takes of Ledare's
# estimates of a model's data, with why (`--estimates`), as their actions
# get the names and the figures alone; from its LedareBlockInfo, with those
# files in its runfiles.
_qualification_arguments = rule(
    implementation = _qualification_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
    },
)

def _qualification_table(name, block, reports, manual = False):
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
    qualification table is rendered from its reports, ..."), with the
    reasons that the reports don't hold, from the block's LedareBlockInfo
    (`name_qualification_arguments`).

    Args:
      name: The block's name.
      block: The block's `name` (`name_library` for an unfinished block),
        which returns its LedareBlockInfo.
      reports: The labels of the block's checks' reports.
      manual: Whether the binary is `manual` and has no launcher, as
        `_signoff_table`'s, of a sweep's variant (`_block_checks`' `swept`),
        as the table holds its reports in its runfiles.
    """
    package = native.package_name()
    binary = name + "_qualification_table"
    arguments = name + "_qualification_arguments"
    _qualification_arguments(
        name = arguments,
        testonly = True,
        block = block,
        tags = ["manual"],
        visibility = _private(),
    )
    target = "--target=//%s:%s" % (package, binary)
    reasons = "@$(rlocationpath :%s)" % arguments
    py_binary(
        python_version = PYTHON_VERSION,
        name = binary,
        testonly = True,
        main_module = "ledare.spec.qualification",
        args = [target, reasons] + ["$(rlocationpaths %s)" % report for report in reports],
        data = [":" + arguments] + reports,
        deps = [Label("//ledare/spec:qualification")],
        tags = ["manual"] if manual else [],
        visibility = _package_default(),
    )
    if manual:
        return
    ledare_table(
        name = binary + "_launcher",
        testonly = True,
        writer = ":" + binary,
        path = name + "_qualification.md",
        writer_args = [target, reasons] + ["$(rlocationpaths %s)" % report for report in reports],
        data = [":" + arguments] + reports,
        visibility = _private(),
    )

# Ledare's own layout invariants whose reports and tests are targets of their
# own; every PDK-listed check is a run of `<block>_<pdk>_signoff_reports` and
# judged by `<block>_<pdk>_signoff`.
_OWN_REPORT_CHECKS = ("lvs", "matching", "symmetry")

# All generated check families. Aggregate suites use the same names as the
# tests' tags.
BLOCK_TEST_CHECKS = list(_OWN_REPORT_CHECKS) + [
    "signoff",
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

def _reading_test_impl(ctx):
    program = ctx.executable.program
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)
    runfiles = ctx.runfiles(files = ctx.files.data).merge_all(
        [target[DefaultInfo].default_runfiles for target in ctx.attr.data] +
        [ctx.attr.program[DefaultInfo].default_runfiles],
    )
    return [DefaultInfo(executable = executable, runfiles = runfiles)]

# A test of a layout's check that a Rust judge runs, or a block's own golden
# test (`_block_golden_test`): the program, run on the test's `args` and
# `data`, the file of its arguments.
_reading_test = rule(
    implementation = _reading_test_impl,
    test = True,
    attrs = {
        "data": attr.label_list(allow_files = True),
        # The program: `//ledare/signoff/reading_tests:reading` for LVS,
        # matching and symmetry; `//ledare/signoff/judge` for `signoff`; or the
        # block golden test's.
        "program": attr.label(
            default = "//ledare/signoff/reading_tests:reading",
            executable = True,
            cfg = "target",
        ),
    },
)

def _layout_check_test(check, **kwargs):
    """The test of a layout's check, of the Rust judge that judges it.

    Args:
      check: The check's key, its test's tag's (`lvs`, `matching`, `symmetry`,
        or `signoff`).
      **kwargs: The test's attributes: its name, size, `args` and `data`.
    """
    if check not in _OWN_REPORT_CHECKS and check != "signoff":
        fail("no tests' program judges Ledare check %s" % check)
    if check not in BLOCK_TEST_CHECKS:
        fail("no aggregate suite for Ledare check %s" % check)
    kwargs["tags"] = kwargs.get("tags", []) + ["ledare_check_" + check]
    if check == "signoff":
        kwargs["program"] = Label("//ledare/signoff/judge")
    _reading_test(**kwargs)

def _check_suites(name):
    """A block's or a variant's suite of each check, `name_<check>_tests`.

    With no `tests`, a suite has every test of its package with its tag,
    collected after the package loads: the tests of every block and variant
    of the package, also those declared after it. So each of a package's
    suites of a check selects the same tests, and `//blocks:<check>_tests`
    names the one of the block that each package is named after
    (decisions/blocks.md, "Generated checks have a tag per check and
    aggregate suites over the real blocks and their variants"). Each target
    declares its own, under its name, as a symbolic macro may declare no
    target that its name doesn't prefix, nor look the package over for one
    that another declared.

    Args:
      name: The block's or the variant's name.
    """
    for check in BLOCK_TEST_CHECKS:
        native.test_suite(
            name = name + "_" + check + "_tests",
            tags = ["ledare_check_" + check],
            visibility = _package_default(),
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

# The report families whose runs' configurations the sign-off table reads:
# what DRC's decks' rules mean (`ledare.DrcJudgeConfig`), the sign-off
# tool's hazards filled (`ledare.SignoffToolConfig`), and the electromigration
# check's limits (`ledare.Electromigration`), whose source and basis its line
# quotes (ledare/signoff/table/inputs.rs).
_TABLE_CONFIGS = ("drc", "electromigration", "signoff")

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

    # A target with a layout, whose table has the layout's lines; a variant
    # without one, of a block with one or without (`layout = False`), has
    # none in its LedareBlockInfo, and its table is a block's without a
    # layout, as its checks are.
    if info.layout:
        args.append("--layout")
    if _draws_diagram(info):
        args.append("--diagram")
    if info.spec:
        args.append("--spec")
    files = []
    for pdk in processes:
        list_file = info.pdks[pdk].list
        args.append("--list=%s|%s" % (pdk, path_of(ctx, list_file)))
        files.append(list_file)
    args += unsimulated_arguments(info.unsimulated)

    for pdk in processes:
        args.append("--process=" + pdk)
        pdk_info = info.pdks[pdk]

        # The PDK's descriptor, what Ledare's planning reads of its simulator,
        # whose cells with modelled mismatch a spec-held guideline's line
        # reads, and its matching configuration (`ledare_matching_config`),
        # whose figures the matching lines read.
        pdk_files = [("--descriptor", pdk_info.descriptor)]
        if pdk_info.simulator:
            pdk_files.append(("--simulator-facts", pdk_info.simulator.facts))
        if pdk_info.matching:
            pdk_files.append(("--matching-config", pdk_info.matching))
        for flag, file in pdk_files:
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
            if LedareSignoffReportsInfo in target:
                # Every report family of the block's sign-off reports; DRC's
                # with the directory of KLayout's report, whose rules that a
                # deck checked the table reads.
                reports_info = target[LedareSignoffReportsInfo]
                for family, run in sorted(reports_info.families.items()):
                    args.append("--report=%s|%s" % (family, path_of(ctx, run.report)))
                    files.append(run.report)
                    if family == "drc" and run.files:
                        args.append("--report=drc_files|" + path_of(ctx, run.files))
                        files.append(run.files)

                    # The run's configuration, of the families whose
                    # configuration the lines read: the DRC judge's, the
                    # sign-off tool's filled and the electromigration
                    # tool's limits (`_TABLE_CONFIGS`).
                    if family in _TABLE_CONFIGS:
                        for config in run.config.to_list():
                            args.append("--config=%s|%s" % (family, path_of(ctx, config)))
                            files.append(config)
                continue
            if LedareLvsInfo in target:
                found = [target[LedareLvsInfo].report]
            elif LedareLayoutInfo in target:
                found = [target[LedareLayoutInfo].circuit]
            else:
                found = target[DefaultInfo].files.to_list()
            args += ["--report=%s|%s" % (check, path_of(ctx, file)) for file in found]
            files += found
        listed_keys = {key: True for key in INVARIANT_CHECKS}
        for entry in pdk_info.checks:
            if entry.kind != "spec_held":
                listed_keys[entry.key] = True
        for pool in pdk_info.pools:
            if pool.opt_out_key:
                listed_keys[pool.opt_out_key] = True
        listed = _listed_arguments(ctx, info, pdk, sorted(listed_keys), path_of = path_of)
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

        # What the block takes of Ledare's estimates there, with why, and
        # its own figures of a check's, from its extraction's file of every
        # estimate (`table` of `ESTIMATE_REASON_READERS`).
        reasons = info.estimate_reasons.get(pdk, {}).get("table")
        if reasons:
            args.append("--estimates=" + path_of(ctx, reasons))
            files.append(reasons)

        # For a laid-out target, its reason-free effective inputs and its
        # direct laid-out children's effective inputs and reports by family.
        if info.layout and pdk in ctx.attr.child_baselines:
            baselines = ctx.attr.child_baselines[pdk][LedareChildBaselinesInfo]
            if baselines.pdk != pdk:
                fail("%s: child_baselines for %s is on %s" % (ctx.label, pdk, baselines.pdk))
            if baselines.label != info.label:
                fail("%s: child_baselines for %s is %s's, not %s's" % (ctx.label, pdk, baselines.label, info.label))
            args.append("--self-inputs=" + path_of(ctx, baselines.effective_inputs))
            files.append(baselines.effective_inputs)
            for field in sorted(baselines.children):
                child_bl = baselines.children[field]
                if child_bl.reports == None:
                    continue
                args.append("--child-inputs=%s|%s|%s" % (
                    field,
                    child_bl.block,
                    path_of(ctx, child_bl.effective_inputs),
                ))
                files.append(child_bl.effective_inputs)
                for family, run in sorted(child_bl.reports.families.items()):
                    args.append("--child-report=%s|%s|%s" % (
                        field,
                        family,
                        path_of(ctx, run.report),
                    ))
                    files.append(run.report)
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
# it has a layout and a spec), each process's compiled `PdkList`
# (`--list=<pdk>|<path>`, supplying its check keys, unfinishing checks, line
# order, titles, omissions, unimplemented reasons and spec-held guidelines),
# and each estimate of a check's figures and each of their readers
# (`--estimate`, `--estimate-reader`); then, on each of its processes, the
# PDK's descriptor and matching configuration (`--descriptor`,
# `--matching-config`), every check's report there with the configuration of
# the runs whose configurations its lines read (`--config`), the spec's
# shards compiled to
# binary (`_compiled_reports`), the circuit that its layout drew and its
# extracted exceptions, guideline declines, transient figures and what it
# takes of Ledare's estimates, with why (`--estimates`), from its
# LedareBlockInfo. With the lists, reports and extracted exceptions in its
# runfiles. With `exec_paths`, paths are written relative to the execution
# root (`file.path`) for build actions (`_signoff_data`); with `processes`,
# only the named PDKs are emitted.
_signoff_table_arguments = rule(
    implementation = _signoff_table_arguments_impl,
    attrs = {
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # Per-process `<name>_<pdk>_child_baselines` targets, keyed by PDK name.
        "child_baselines": attr.string_keyed_label_dict(providers = [LedareChildBaselinesInfo]),
        # Write execroot paths (`file.path`) instead of runfiles rlocations,
        # for build actions such as `_signoff_data`.
        "exec_paths": attr.bool(default = False),
        # Subset of the block's processes to emit; empty emits all.
        "processes": attr.string_list(),
        # Every check's report, by "<pdk>|<check>": Ledare's own invariants
        # (`_OWN_REPORT_CHECKS`), the block's sign-off reports target
        # (`signoff_reports`), `spec` (its shards) and `postlayout`, and the
        # layout's circuit (`circuit`).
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

def _signoff_table(name, block, reports, test_tags = [], child_baselines = {}, manual = False):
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
      reports: Every check's report, by "<pdk>|<check>".
      test_tags: What the test is tagged (`_block_checks`).
      child_baselines: Dict from PDK name to `:<name>_<pdk>_child_baselines`.
      manual: Whether the binary is `manual` and has no launcher, of a
        sweep's variant (`_block_checks`' `swept`), as the table holds its
        reports in its runfiles, so that no wildcard builds it, nor
        `//ledare/tables:render`, which finds launchers by their tag, manual
        or not.
    """
    package = native.package_name()
    binary = name + "_signoff_table"
    target = "//%s:%s" % (package, binary)
    _signoff_table_arguments(
        name = binary + "_arguments",
        testonly = True,
        block = block,
        child_baselines = child_baselines,
        reports = reports,
        tags = ["manual"],
        visibility = _private(),
    )
    signoff_table_binary(
        name = binary,
        testonly = True,
        arguments = ":" + binary + "_arguments",
        target = target,
        tags = ["manual"] if manual else [],
        visibility = _package_default(),
    )
    if not manual:
        ledare_table(
            name = binary + "_launcher",
            testonly = True,
            writer = ":" + binary,
            path = name + "_signoff.md",
            visibility = _private(),
        )
    signoff_table_consistency_test(
        name = binary + "_consistency_test",
        size = "small",
        arguments = ":" + binary + "_arguments",
        table = ":" + binary,
        target = target,
        tags = test_tags,
        visibility = _package_default(),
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

def _signoff_data_targets(name, block, processes, reports, child_baselines = {}, layout = False):
    """Per-PDK manual sign-off data (`name_<pdk>_signoff_data`) and view (`name_<pdk>_signoff_view`) targets.

    `layout` is whether the target has a layout, whose view the sign-off
    view embeds.
    """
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
            block = block,
            child_baselines = {pdk: child_baselines[pdk]} if pdk in child_baselines else {},
            exec_paths = True,
            processes = [pdk],
            reports = pdk_reports,
            tags = ["manual"],
            visibility = _private(),
        )
        _signoff_data(
            name = stem,
            testonly = True,
            arguments = ":" + stem + "_arguments",
            data = stem + ".binpb",
            pdk = pdk,
            tags = ["manual"],
            target = target,
            visibility = _private(),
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
            visibility = _package_default(),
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

    if ctx.attr.verification_view != None:
        tabs.append(("Verification", ctx.attr.verification_view[OutputGroupInfo].fragment.to_list()[0]))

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
# Requirements, Layout, Verification, and Signoff. Adds no dependencies to `_block`;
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
        "verification_view": attr.label(),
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
            verification_view = ":%s_%s_verification_view" % (name, pdk) if spec else None,
            tags = ["manual"],
            visibility = _package_default(),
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
# and a block's sign-off reports from a block's provider with shortfalls
# that no fixture has, with one of their reports alone for a test that
# reads it by its path (`signoff_report`), the symmetry check's pool and readings of a block
# that takes Ledare's estimates of a mismatch as no fixture's layout does,
# or the children test's of a real parent whose
# children state lifetimes, which no fixture's do: made by the macros, a
# failing one would break every test that reads it, and a block's are
# private to its package. And the rules of a variant's `name`, its code
# without its layout's and its parameters' file, which framework_tests makes
# on a sweep's variant, each refused (`_swept_base`), as a refused variant's
# targets, made by the macro, would fail `bazel build //...`; and
# `ledare_sweep` with targets of a test's own in the place of some reports,
# to show how its reader attributes each failure (`_sweep_with_stand_ins`),
# and a sweep's entry of a key of a fixture PDK's list, of a block's sign-off
# reports on it, to show which runs it projects (`_sweep_key_entry_test`), and
# a variant's entry of the other runs (`_sweep_runs_entry_test`). And a
# target's tested index for the matching check (`_matching_index`), of
# children or a layout that disagree with its LedareBlockInfo, to show how it
# refuses them.
# Blocks use the macros.
rules_for_tests = struct(
    block = _block,
    block_under_test_files = _block_under_test_files,
    child_baselines = _child_baselines,
    matching_index = _matching_index,
    layout_edit = _layout_edit,
    exceptions_extract = _exceptions_extract,
    facts = _facts,
    parameters_descriptors = _parameters_descriptors,
    spec_check_report = _spec_check_report,
    block_parameters = _block_parameters,
    manual_block = _manual_block,
    manual_variant = _manual_variant,
    manual_tests_variant = _manual_tests_variant,
    variant_requirements = _block_requirements,
    golden_arguments = _golden_arguments,
    sweep_estimates = _sweep_estimates,
    symmetry_arguments = _symmetry_arguments,
    verification_measurement_types = _verification_measurement_types,
    symmetry_readings = _symmetry_readings,
    signoff_arguments = signoff_arguments,
    signoff_tree_arguments = signoff_tree_arguments,
    signoff_reports = signoff_reports,
    signoff_report = signoff_report,
    pool_readings = _pool_readings,
    block_answers = _block_answers,
    matching_arguments = _matching_arguments,
    children_arguments = _children_arguments,
    block_proto_binary = _block_proto_binary,
    schematic = _schematic,
    schematic_circuit = _schematic_circuit,
    sweep = _sweep_with_stand_ins,
    sweep_key_entry = _sweep_key_entry_test,
    sweep_runs_entry = _sweep_runs_entry_test,
    sweep_pdk_entry = _sweep_pdk_entry_test,
    swept_keys = _SWEPT_KEYS,
)
