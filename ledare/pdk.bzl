# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The `ledare_pdk` rule and `PdkInfo` provider.

A PDK is a target of `ledare_pdk`, in a package of its own (`pdks/<pdk>`),
returning `PdkInfo`. Each field of `PdkInfo` is a file, depset or map of its
own so that an action takes only what it reads and an edit of one file reruns
its readers alone. A block is given its project's table of PDKs (`pdks = PDKS`,
mapping short name to `ledare_pdk` label), its facts carry the `PdkInfo` map
(`PdkSetInfo`), and `LedareBlockInfo` forwards it to every later rule.
"""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load(
    "//ledare:checked_quantities.bzl",
    _CHECK_QUANTITIES = "CHECK_QUANTITIES",
    _checked_quantities_action = "checked_quantities_action",
)
load(
    "//ledare:pdk_checks.bzl",
    _PdkCheckConfigInfo = "PdkCheckConfigInfo",
    _PdkCheckInfo = "PdkCheckInfo",
    _PdkCheckToolInfo = "PdkCheckToolInfo",
    _PdkEstimateInfo = "PdkEstimateInfo",
    _PdkPoolInfo = "PdkPoolInfo",
    _check_config = "check_config",
    _ledare_check = "ledare_check",
    _ledare_check_tool = "ledare_check_tool",
    _ledare_estimate = "ledare_estimate",
    _ledare_pool = "ledare_pool",
    _parse_omissions = "parse_omissions",
    _validate_pdk_checks_and_pools = "validate_pdk_checks_and_pools",
    _write_pdk_list = "write_pdk_list",
)
load(
    "//ledare:pdk_matching.bzl",
    _PdkMatchingInfo = "PdkMatchingInfo",
    _ledare_matching_config = "ledare_matching_config",
)
load(
    "//ledare:pdk_simulator.bzl",
    _PdkSimulatorInfo = "PdkSimulatorInfo",
    _ledare_simulator = "ledare_simulator",
)
load(
    "//ledare:pdk_tools.bzl",
    _PdkLayoutToolInfo = "PdkLayoutToolInfo",
    _ledare_layout_tool = "ledare_layout_tool",
    _validate_pdk_layout_tool = "validate_pdk_layout_tool",
)
load("//ledare:pool_answers.bzl", _ledare_pool_answers = "ledare_pool_answers")
load("//ledare:runfiles.bzl", "rlocationpath")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

# Re-exported so a PDK package can load `ledare_pdk`, `ledare_check`,
# `ledare_check_tool`, `check_config`, `ledare_pool`, `ledare_pool_answers`,
# `ledare_estimate`, `ledare_layout_tool`, `ledare_matching_config`, and
# `ledare_simulator` from `//ledare:pdk.bzl`.
PdkCheckConfigInfo = _PdkCheckConfigInfo
PdkCheckInfo = _PdkCheckInfo
PdkCheckToolInfo = _PdkCheckToolInfo
PdkEstimateInfo = _PdkEstimateInfo
PdkLayoutToolInfo = _PdkLayoutToolInfo
PdkMatchingInfo = _PdkMatchingInfo
PdkPoolInfo = _PdkPoolInfo
PdkSimulatorInfo = _PdkSimulatorInfo
check_config = _check_config
ledare_check = _ledare_check
ledare_check_tool = _ledare_check_tool
ledare_estimate = _ledare_estimate
ledare_layout_tool = _ledare_layout_tool
ledare_matching_config = _ledare_matching_config
ledare_pool = _ledare_pool
ledare_pool_answers = _ledare_pool_answers
ledare_simulator = _ledare_simulator

_LEDARE_REPO = Label("//ledare:internal").repo_name

PdkInfo = provider(
    doc = "A PDK's compiled files, models, check list, configurations and metadata, returned by `ledare_pdk`.",
    fields = {
        "cell_devices": "Compiled `ledare.CellDevices` `.binpb` File (from `simulator`), or None.",
        "checks": "List of `PdkCheckInfo` providers in the order declared on `ledare_pdk.checks`.",
        "descriptor": "Compiled `ledare.Pdk` `.binpb` File, which the check of its quantities' kinds and dimensions wrote (`ledare_pdk_descriptor`, or `ledare_pdk`'s own check), so that no reader reads one that the check didn't pass.",
        "estimate_read_files": "Dict from estimate name to its `_read.binpb` File.",
        "estimates": "Sorted list of `PdkEstimateInfo` providers gathered from `ledare_pdk.estimates` and `simulator.estimates` (ordered by estimate name).",
        "extraction": "Optional `PdkLayoutToolInfo` (`kind == \"extraction\"`) for parasitic layout extraction, or None.",
        "fill": "Optional `PdkLayoutToolInfo` (`kind == \"fill\"`) for layout fill and mirrored-fill counting, or None.",
        "guideline_matching_rules": "Sorted list of matching rule names whose published basis is a guideline on this PDK.",
        "installed": "List of `struct(label = <str>, files = <depset of Files>)` for the PDK's installed tree and copies of its models, which `no_dependency_test` forbids from check programs.",
        "invariant_left_out": "Dict from Ledare invariant key (such as `\"matching\"`) to list of `struct(what, reason, guideline)` omissions.",
        "label": "The canonical Label of the `ledare_pdk` target, by which a parent and its children are held to one PDK per name.",
        "layer_properties": "Depset of Files for KLayout layer properties (`.lyp` and root marker).",
        "layer_properties_file": "The PDK's KLayout layer properties (`.lyp`) File, or None.",
        "list": "Compiled `ledare.PdkList` `.binpb` File for this PDK's checks and pools.",
        "lvs": "Optional `PdkLayoutToolInfo` (`kind == \"lvs\"`) for layout-versus-schematic verification, or None.",
        "manifest": "Compiled `ledare.PdkManifest` `.binpb` File with `EXEC_PATH` paths for build actions.",
        "matching": "Compiled `ledare.MatchingConfig` `.binpb` File of the matching invariant (`ledare_matching_config`), or None.",
        "model_bins": "Compiled `ledare.ModelBins` `.binpb` File, or None.",
        "name": "The PDK's short name (`pdk_name`, defaulting to the target's name), held equal to the descriptor's `name` field by a validation action.",
        "pools": "List of `PdkPoolInfo` providers in the order declared on `ledare_pdk.pools`.",
        "root": "The PDK's `PDK_ROOT` marker File, or None.",
        "runfiles_manifest": "Compiled `ledare.PdkManifest` `.binpb` File with `RLOCATION_PATH` paths for tests and `bazel run` binaries.",
        "simulator": "Optional `PdkSimulatorInfo` for circuit simulation, or None.",
        "stress_coefficients": "Dict from stress estimate name to its `_coefficients.binpb` File.",
        "validation": "Depset of validation Files for this PDK (the descriptor-name check), which every block that reads the PDK carries in its `_validation` group.",
    },
)

PdkDescriptorInfo = provider(
    doc = "A PDK's descriptor as `ledare_pdk_descriptor` writes it: compiled, and checked, each quantity of its field's kind and dimension.",
    fields = {
        "descriptor": "The checked `ledare.Pdk` `.binpb` File, which every reader of the descriptor reads.",
    },
)

PdkSetInfo = provider(
    doc = "Map of PDK short names to `PdkInfo` carried on a block's or variant's `_facts` target.",
    fields = {
        "pdks": "Dict from PDK short name to `PdkInfo`.",
    },
)

def _canonical_name(label):
    return "//%s:%s" % (label.package, label.name) if not label.repo_name else str(label)

def _target_files(target):
    """A target's own files, matching `ledare/dependency_test.bzl`'s `_files`."""
    files = target[DefaultInfo].files.to_list()
    if target.label.repo_name and target.label.repo_name != _LEDARE_REPO:
        files += [
            f
            for f in target[DefaultInfo].default_runfiles.files.to_list()
            if f.owner and f.owner.repo_name == target.label.repo_name
        ]
    return depset(files)

def _checked_descriptor(ctx, src, out):
    """`src`, a PDK's descriptor, checked into `out`.

    A textproto is compiled first to `_<name>/unchecked.binpb`, a path of the
    target's own that only the check reads; the check writes `out`, the
    compiled bytes unchanged, once each quantity is of its field's kind and
    dimension (`checked_quantities_action`), and fails otherwise, so that no
    reader of `out` reads a descriptor that it didn't pass.

    Args:
      ctx: The rule's context, with `_pdk_proto`, `_binary_proto_compiler`
        and `_check_quantities`.
      src: The descriptor, a `.txtpb` or a `.binpb` that nothing checked.
      out: The File that the descriptor's readers read, declared.
    """
    descriptor_sets = ctx.attr._pdk_proto[ProtoInfo].transitive_descriptor_sets
    compiled = src
    if src.extension == "txtpb":
        compiled = ctx.actions.declare_file("_%s/unchecked.binpb" % ctx.label.name)
        binary_proto_action(
            ctx,
            src = src,
            out = compiled,
            message = "ledare.Pdk",
            descriptor_sets = descriptor_sets,
        )
    _checked_quantities_action(
        ctx,
        src = compiled,
        out = out,
        message = "ledare.Pdk",
        descriptor_sets = descriptor_sets,
        source = src.short_path,
    )

def _ledare_pdk_descriptor_impl(ctx):
    out = ctx.actions.declare_file(ctx.attr.out)
    _checked_descriptor(ctx, ctx.file.src, out)
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        PdkDescriptorInfo(descriptor = out),
    ]

ledare_pdk_descriptor = rule(
    implementation = _ledare_pdk_descriptor_impl,
    doc = """A PDK's descriptor, `src`, compiled and checked into `out`.

`src`, a `ledare.Pdk` textproto, is compiled as `binary_proto` compiles it, to
a path of the target's own, and the check of its quantities' kinds and
dimensions writes `out`, the same bytes, once each quantity is of its
field's kind and dimension, as the loader holds a block's requirements
(decisions/specs.md, "Every Quantity field of every proto states its
dimension and its kind, ..."); a descriptor of another kind fails it. Its
only output is `out`, so that `ledare_pdk`, the pool answers, the models'
and the sign-off configurations, and every other reader of the target, read
the checked descriptor alone; `ledare_pdk` takes it as checked
(`PdkDescriptorInfo`).
""",
    attrs = {
        "out": attr.string(
            mandatory = True,
            doc = "The checked descriptor's file name, as `<pdk>.binpb`.",
        ),
        "src": attr.label(
            allow_single_file = [".txtpb"],
            mandatory = True,
            doc = "The PDK's descriptor, a `ledare.Pdk` textproto.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_check_quantities": _CHECK_QUANTITIES,
        "_pdk_proto": attr.label(
            default = "//ledare/pdk:pdk_proto",
            providers = [ProtoInfo],
        ),
    },
)

def _textproto_str(value):
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'

def _write_manifest(
        ctx,
        suffix,
        path_kind,
        path_of,
        pdk_name,
        descriptor,
        cell_devices,
        model_bins,
        root,
        sets,
        layer_properties,
        simulator_facts,
        spice_card_format,
        estimate_read_files,
        stress_coefficients,
        simulator):
    out = ctx.actions.declare_file(ctx.label.name + suffix + ".binpb")
    lines = [
        "name: " + _textproto_str(pdk_name),
        "path_kind: " + path_kind,
        "descriptor: " + _textproto_str(path_of(descriptor)),
    ]
    for field_name, file in [
        ("cell_devices", cell_devices),
        ("model_bins", model_bins),
        ("root", root),
        ("layer_properties", layer_properties),
        ("simulator_facts", simulator_facts),
        ("spice_card_format", spice_card_format),
    ]:
        if file != None:
            lines.append("%s: %s" % (field_name, _textproto_str(path_of(file))))

    # The simulator's sets of models, in its order, each by its name and
    # the directory of its models.
    for found in sets:
        lines.append("model_sets {")
        lines.append("  name: " + _textproto_str(found.name))
        lines.append("  root: " + _textproto_str(path_of(found.models)))
        lines.append("}")

    # The simulator's programs, and the compile program's own files, as its
    # action gives them, for an in-process caller (ledare/sim/kernel.py).
    if simulator != None:
        for flag, file in simulator.compile_files:
            lines.append("compile_files {")
            lines.append("  flag: " + _textproto_str(flag))
            lines.append("  path: " + _textproto_str(path_of(file)))
            lines.append("}")
        lines.append("compile_program: " + _textproto_str(path_of(simulator.compile.executable)))
        lines.append("solve_program: " + _textproto_str(path_of(simulator.solve.executable)))
    for field_name, entries in [
        ("estimate_read_files", estimate_read_files),
        ("stress_coefficients", stress_coefficients),
    ]:
        for key, file in sorted(entries.items()):
            lines.append("%s {" % field_name)
            lines.append("  key: " + _textproto_str(key))
            lines.append("  value: " + _textproto_str(path_of(file)))
            lines.append("}")
    txtpb = ctx.actions.declare_file(ctx.label.name + suffix + ".txtpb")
    ctx.actions.write(txtpb, "\n".join(lines) + "\n")
    binary_proto_action(
        ctx,
        src = txtpb,
        out = out,
        message = "ledare.PdkManifest",
        descriptor_sets = ctx.attr._manifest_proto[ProtoInfo].transitive_descriptor_sets,
    )
    return out

def _layer_properties_file(ctx):
    lyp_files = [f for f in ctx.files.layer_properties if f.extension == "lyp"]
    if len(lyp_files) > 1:
        fail("%s: layer_properties must contain at most one .lyp file, got %s" % (
            ctx.label,
            ", ".join([f.short_path for f in lyp_files]),
        ))
    if not lyp_files:
        non_marker = [f for f in ctx.files.layer_properties if f.basename != "PDK_ROOT"]
        if non_marker:
            fail("%s: layer_properties has no .lyp file (got %s)" % (
                ctx.label,
                ", ".join([f.short_path for f in non_marker]),
            ))
        return None
    return lyp_files[0]

def _check_unique_sorted(ctx, attr_name, values, allowed = None):
    seen = {}
    for value in values:
        if not value or value != value.strip():
            fail("%s: %s contains blank or untrimmed entry %r" % (ctx.label, attr_name, value))
        if value in seen:
            fail("%s: %s lists %r more than once" % (ctx.label, attr_name, value))
        if allowed != None and value not in allowed:
            fail("%s: %s names unknown entry %r" % (ctx.label, attr_name, value))
        seen[value] = True
    return sorted(seen.keys())

_PDK_NAME_FIRST_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
_PDK_NAME_CHARS = _PDK_NAME_FIRST_CHARS + "0123456789_-"

def _validate_pdk_name(label, pdk_name):
    if (
        not pdk_name or
        pdk_name[0] not in _PDK_NAME_FIRST_CHARS or
        any([ch not in _PDK_NAME_CHARS for ch in pdk_name.elems()])
    ):
        fail("%s: pdk_name %r must match [A-Za-z][A-Za-z0-9_-]*" % (label, pdk_name))

def _ledare_pdk_impl(ctx):
    pdk_name = ctx.attr.pdk_name or ctx.label.name
    _validate_pdk_name(ctx.label, pdk_name)

    # The descriptor that every reader reads, each quantity of its field's
    # kind and dimension, as a block's requirements' are: a spec reads its
    # figures by name, `pdk().device_classes["core"]...`, which the checker
    # types by the field and the runner by the file. One that
    # `ledare_pdk_descriptor` checked, as each PDK package's is, is read as
    # it is, its path and bytes unchanged; a textproto is checked into
    # `<name>.binpb`, and a `.binpb` that nothing checked into a path of the
    # target's own, so that no producer's file meets the check's.
    if PdkDescriptorInfo in ctx.attr.descriptor:
        descriptor = ctx.attr.descriptor[PdkDescriptorInfo].descriptor
    elif ctx.file.descriptor.extension == "txtpb":
        descriptor = ctx.actions.declare_file(ctx.label.name + ".binpb")
        _checked_descriptor(ctx, ctx.file.descriptor, descriptor)
    else:
        descriptor = ctx.actions.declare_file("_%s/descriptor.binpb" % ctx.label.name)
        _checked_descriptor(ctx, ctx.file.descriptor, descriptor)
    simulator = ctx.attr.simulator[_PdkSimulatorInfo] if ctx.attr.simulator != None else None
    cell_devices = simulator.cell_devices if simulator != None else None
    sets = simulator.model_sets if simulator != None else []
    simulator_facts = simulator.facts if simulator != None else None
    spice_card_format = simulator.spice_card_format if simulator != None else None

    estimates_by_name = {}
    for target in ctx.attr.estimates:
        est = target[_PdkEstimateInfo]
        if est.name in estimates_by_name:
            fail("%s: estimates lists %r more than once (%s and %s)" % (
                ctx.label,
                est.name,
                estimates_by_name[est.name].label,
                est.label,
            ))
        estimates_by_name[est.name] = est
    if simulator != None:
        for est in simulator.estimates:
            if est.name in estimates_by_name:
                fail("%s: estimate %r is listed on both ledare_pdk.estimates (%s) and simulator %s (%s)" % (
                    ctx.label,
                    est.name,
                    estimates_by_name[est.name].label,
                    simulator.label,
                    est.label,
                ))
            estimates_by_name[est.name] = est
    estimates = [estimates_by_name[name] for name in sorted(estimates_by_name)]
    estimate_read_files = {est.name: est.file for est in estimates}
    stress_coefficients = {est.name: est.coefficients for est in estimates if est.fills == "stress"}
    estimate_files = (
        [est.file for est in estimates] +
        [est.coefficients for est in estimates if est.coefficients != None]
    )

    # Validation action holding the descriptor's own `name` field to `pdk_name`
    # and requiring every declared estimate's files to exist and build.
    validated = ctx.actions.declare_file(ctx.label.name + ".pdk_name.validated")
    ctx.actions.run(
        executable = ctx.executable._validate_pdk_name,
        arguments = [
            "--descriptor=" + descriptor.path,
            "--pdk-name=" + pdk_name,
            "--target=" + str(ctx.label),
            "--out=" + validated.path,
        ] + ["--estimate-file=" + f.path for f in estimate_files],
        inputs = [descriptor] + estimate_files,
        outputs = [validated],
        mnemonic = "LedareValidatePdkName",
        progress_message = "Validating PDK name for %{label}",
    )

    guideline_matching_rules = _check_unique_sorted(ctx, "guideline_matching_rules", ctx.attr.guideline_matching_rules)

    # The matching configuration is filled from every estimate of the PDK's
    # that answers `matching`, as the `matching` answers set was, and from no
    # other, each the very target that the PDK declares, as each tool's
    # configuration's are (`validate_pdk_checks_and_pools`), so that the
    # figures that the report holds a block to and the estimates that a block
    # declines are the PDK's.
    matching = ctx.attr.matching[_PdkMatchingInfo] if ctx.attr.matching else None
    declared = {est.name: est for est in estimates}
    expected = sorted([est.name for est in estimates if est.fills == "signoff" and est.answers == "matching"])
    if not matching and expected:
        fail("%s: the estimates %s fill the matching invariant's figures, but the PDK declares no `matching` configuration (`ledare_matching_config`) for them to fill" % (
            ctx.label,
            expected,
        ))
    if matching:
        for est in matching.estimates:
            if est.name not in declared:
                fail("%s: matching %s takes estimate %r (%s), which this PDK does not declare in `estimates`" % (
                    ctx.label,
                    matching.label,
                    est.name,
                    est.label,
                ))
            if declared[est.name].label != est.label:
                fail("%s: matching %s takes estimate %r from %s, but this PDK declares %s" % (
                    ctx.label,
                    matching.label,
                    est.name,
                    est.label,
                    declared[est.name].label,
                ))
        taken = sorted([est.name for est in matching.estimates])
        if taken != expected:
            fail("%s: matching %s is filled from the estimates %s, but the PDK's estimates of `matching` are %s" % (
                ctx.label,
                matching.label,
                taken or "[]",
                expected or "[]",
            ))

    installed = [
        struct(label = _canonical_name(target.label), files = _target_files(target))
        for target in ctx.attr.installed
    ]
    for found in sets:
        installed.append(struct(
            label = _canonical_name(found.models_label),
            files = depset([found.models]),
        ))

    layer_properties_file = _layer_properties_file(ctx)

    extraction = _validate_pdk_layout_tool(ctx, "extraction", ctx.attr.extraction, "extraction")
    lvs = _validate_pdk_layout_tool(ctx, "lvs", ctx.attr.lvs, "lvs")
    fill = _validate_pdk_layout_tool(ctx, "fill", ctx.attr.fill, "fill")

    # The PDK's cards' facts, how its devices are written as SPICE cards and
    # the netlists' unit of length, are one file, which its SPICE simulator
    # and its extraction and LVS tools each take (decisions/pdks_and_tools.md,
    # "The cards' facts that extraction, LVS and a SPICE simulator share are a
    # toolbox configuration of their own"): one file, as the extraction reads
    # the netlists that the simulator writes by them. A PDK without a
    # simulator names its tools' in its manifest. A simulator without a file
    # of them, whose configuration states them itself, is refused beside
    # tools that take one, as nothing would hold the two to each other.
    for name, tool in [("extraction", extraction), ("lvs", lvs)]:
        if tool == None:
            continue
        if simulator != None and spice_card_format == None:
            fail(("%s: the PDK's simulator (%s) takes no file of the cards' facts, where `%s` (%s) " +
                  "takes %s; give the simulator that file (`spice_card_format`), so that one file " +
                  "holds them") % (
                ctx.label,
                simulator.label,
                name,
                tool.label,
                tool.spice_card_format.short_path,
            ))
        if spice_card_format == None:
            spice_card_format = tool.spice_card_format
        elif tool.spice_card_format != spice_card_format:
            fail(("%s: `%s` (%s) takes %s as its `spice_card_format`, where the PDK's simulator " +
                  "and its other tools take %s; give each the one file of the cards' facts") % (
                ctx.label,
                name,
                tool.label,
                tool.spice_card_format.short_path,
                spice_card_format.short_path,
            ))

    checks = [target[_PdkCheckInfo] for target in ctx.attr.checks]
    pools = [target[_PdkPoolInfo] for target in ctx.attr.pools]
    _validate_pdk_checks_and_pools(ctx, checks, pools, estimates)
    matching_omissions = _parse_omissions(
        ctx.label,
        "matching_left_out",
        "matching_left_out_guidelines",
        ctx.attr.matching_left_out,
        ctx.attr.matching_left_out_guidelines,
    )
    invariant_left_out = {"matching": matching_omissions} if matching_omissions else {}
    pdk_list = _write_pdk_list(
        ctx,
        pdk_name,
        checks,
        pools,
        estimates,
        invariant_left_out,
        ctx.attr._list_proto,
        guideline_matching_rules = guideline_matching_rules,
    )

    manifest = _write_manifest(
        ctx,
        "_manifest",
        "EXEC_PATH",
        lambda f: f.path,
        pdk_name,
        descriptor,
        cell_devices,
        ctx.file.model_bins,
        ctx.file.root,
        sets,
        layer_properties_file,
        simulator_facts,
        spice_card_format,
        estimate_read_files,
        stress_coefficients,
        simulator,
    )
    runfiles_manifest = _write_manifest(
        ctx,
        "_runfiles_manifest",
        "RLOCATION_PATH",
        lambda f: rlocationpath(ctx, f),
        pdk_name,
        descriptor,
        cell_devices,
        ctx.file.model_bins,
        ctx.file.root,
        sets,
        layer_properties_file,
        simulator_facts,
        spice_card_format,
        estimate_read_files,
        stress_coefficients,
        simulator,
    )

    return [
        DefaultInfo(
            files = depset([descriptor]),
            runfiles = ctx.runfiles(files = [descriptor]),
        ),
        OutputGroupInfo(
            _validation = depset([validated]),
            descriptor = depset([descriptor]),
            list = depset([pdk_list]),
            manifest = depset([manifest]),
            runfiles_manifest = depset([runfiles_manifest]),
        ),
        PdkInfo(
            cell_devices = cell_devices,
            checks = checks,
            descriptor = descriptor,
            estimate_read_files = estimate_read_files,
            estimates = estimates,
            extraction = extraction,
            fill = fill,
            guideline_matching_rules = guideline_matching_rules,
            installed = installed,
            invariant_left_out = invariant_left_out,
            label = ctx.label,
            layer_properties = depset(ctx.files.layer_properties),
            layer_properties_file = layer_properties_file,
            list = pdk_list,
            lvs = lvs,
            manifest = manifest,
            matching = matching.config if matching else None,
            model_bins = ctx.file.model_bins,
            name = pdk_name,
            pools = pools,
            root = ctx.file.root,
            runfiles_manifest = runfiles_manifest,
            simulator = simulator,
            stress_coefficients = stress_coefficients,
            validation = depset([validated]),
        ),
    ]

ledare_pdk = rule(
    implementation = _ledare_pdk_impl,
    doc = """Declares a PDK target returning `PdkInfo`.

Takes a descriptor that `ledare_pdk_descriptor` compiled and checked as it is,
or compiles a `.txtpb` descriptor to a binary proto (or takes an
already-compiled `.binpb` file) and checks that each of its quantities is of
its field's kind and dimension, so that no reader of `PdkInfo.descriptor`
reads one that the check didn't pass; validates that the descriptor's `name`
field matches `pdk_name` (by default the target's name); and exposes the PDK's files,
simulator, tools, matching configuration, estimates and guideline basis through
`PdkInfo`.
""",
    attrs = {
        "checks": attr.label_list(
            providers = [_PdkCheckInfo],
            doc = "The PDK's list of sign-off check entries (`ledare_check`), in sign-off table line order.",
        ),
        "descriptor": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's descriptor (`ledare.Pdk`): a `ledare_pdk_descriptor`, which checked it, or a `.txtpb` or `.binpb`, which this target checks.",
        ),
        "estimates": attr.label_list(
            providers = [_PdkEstimateInfo],
            doc = "The PDK package's estimates (`ledare_estimate`), combined with `simulator.estimates`.",
        ),
        "extraction": attr.label(
            providers = [_PdkLayoutToolInfo],
            doc = "Optional parasitic extraction layout tool (`ledare_layout_tool` with `kind = \"extraction\"`).",
        ),
        "fill": attr.label(
            providers = [_PdkLayoutToolInfo],
            doc = "Optional layout fill tool (`ledare_layout_tool` with `kind = \"fill\"`).",
        ),
        "guideline_matching_rules": attr.string_list(
            doc = "Matching rule names whose published basis is a guideline on this PDK.",
        ),
        "installed": attr.label_list(
            allow_files = True,
            doc = "Targets representing the PDK's installed tree, forbidden from check programs' runfiles.",
        ),
        "layer_properties": attr.label_list(
            allow_files = True,
            doc = """KLayout layer properties for layout views and renders: at most one `.lyp`
file, which the manifest names, and the PDK's `PDK_ROOT` marker, which the GDS
view still reads. A group of several `.lyp` files, such as a default and a debug
palette, is refused; pass the default alone.""",
        ),
        "lvs": attr.label(
            providers = [_PdkLayoutToolInfo],
            doc = "Optional LVS layout tool (`ledare_layout_tool` with `kind = \"lvs\"`).",
        ),
        "matching": attr.label(
            providers = [_PdkMatchingInfo],
            doc = "The matching invariant's configuration (`ledare_matching_config`): the PDK's figures of the check, filled from its estimates of `matching`, and poly's resistance per square.",
        ),
        "matching_left_out": attr.string_dict(
            doc = "Rule-level omissions shown on Ledare's `matching` invariant line in the sign-off table, mapping subject (`what`) to rest of sentence (`reason`).",
        ),
        "matching_left_out_guidelines": attr.string_dict(
            doc = "Guideline-level omissions shown on Ledare's `matching` invariant line in the sign-off table, mapping subject (`what`) to rest of sentence (`reason`).",
        ),
        "model_bins": attr.label(
            allow_single_file = [".binpb"],
            doc = "Compiled `ledare.ModelBins` `.binpb` file.",
        ),
        "pdk_name": attr.string(
            doc = "The PDK's short name. Defaults to the target's name (`ctx.label.name`).",
        ),
        "pools": attr.label_list(
            providers = [_PdkPoolInfo],
            doc = "The PDK's declared layout simulation pools (`ledare_pool`).",
        ),
        "root": attr.label(
            allow_single_file = True,
            doc = "The PDK's `PDK_ROOT` marker file.",
        ),
        "simulator": attr.label(
            providers = [_PdkSimulatorInfo],
            doc = "Optional circuit simulator (`ledare_simulator`).",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_check_quantities": _CHECK_QUANTITIES,
        "_list_proto": attr.label(
            default = "//ledare/pdk:list_proto",
            providers = [ProtoInfo],
        ),
        "_manifest_proto": attr.label(
            default = "//ledare/pdk:manifest_proto",
            providers = [ProtoInfo],
        ),
        "_pdk_proto": attr.label(
            default = "//ledare/pdk:pdk_proto",
            providers = [ProtoInfo],
        ),
        "_validate_pdk_name": attr.label(
            default = "//ledare/pdk:validate_pdk_name",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _shell_quoted(text):
    return "'" + text.replace("'", "'\\''") + "'"

# The program that `ledare_pdk_render` writes. It tries the runfiles directory
# that its caller names (`RUNFILES_DIR`), as `bazel test` and a Python caller
# do, and falls back to its own beside it (`$0.runfiles`), as `bazel run` makes,
# so a stale `RUNFILES_DIR` doesn't hide a populated tree beside the wrapper;
# both of its paths are rlocation paths, which name a file of a populated
# runfiles directory directly. A runfiles manifest alone can't run the renderer,
# whose Python launcher needs the directory, so it reads none and says so.
_RENDER_WRAPPER = """#!/bin/sh
set -eu
dir=""
for candidate in "${{RUNFILES_DIR:-}}" "$0.runfiles"; do
  [ -n "$candidate" ] || continue
  case "$candidate" in
    /*) ;;
    *) candidate="$PWD/$candidate" ;;
  esac
  if [ -e "$candidate/"{renderer} ] && [ -e "$candidate/"{manifest} ]; then
    dir="$candidate"
    break
  fi
done
if [ -z "$dir" ]; then
  echo "$0: runfiles directory not found, or not populated: ${{RUNFILES_DIR:-$0.runfiles}}" >&2
  echo "$0: Ledare's Python programs need one; a runfiles manifest alone, as with --enable_runfiles=no, is not supported" >&2
  exit 1
fi
RUNFILES_DIR="$dir"
export RUNFILES_DIR
unset RUNFILES_MANIFEST_FILE
exec "$dir/"{renderer} "--pdk-manifest=$dir/"{manifest} "$@"
"""

def _ledare_pdk_render_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    renderer = ctx.attr._render[DefaultInfo]
    executable = renderer.files_to_run.executable
    files = [executable, pdk_info.runfiles_manifest, pdk_info.descriptor]
    if pdk_info.layer_properties_file != None:
        files.append(pdk_info.layer_properties_file)

    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(
        script,
        _RENDER_WRAPPER.format(
            renderer = _shell_quoted(rlocationpath(ctx, executable)),
            manifest = _shell_quoted(rlocationpath(ctx, pdk_info.runfiles_manifest)),
        ),
        is_executable = True,
    )
    runfiles = ctx.runfiles(
        files = files,
    ).merge(renderer.default_runfiles)
    return [
        DefaultInfo(
            executable = script,
            runfiles = runfiles,
        ),
        OutputGroupInfo(
            _validation = pdk_info.validation,
        ),
    ]

ledare_pdk_render = rule(
    implementation = _ledare_pdk_render_impl,
    executable = True,
    doc = """Declares a standalone layout renderer bound to one `ledare_pdk` target.

Runs `//ledare/view/layout:render` with `--pdk-manifest` bound to the PDK's
`RLOCATION_PATH` manifest (a caller cannot override `--pdk-manifest`, though
`--layer-properties` may still override the `.lyp` per invocation). The
wrapper's runfiles carry only the renderer's own runfiles, the PDK's runfiles
manifest, its descriptor, and its KLayout layer properties file — never
simulator models, model bins, check configurations, or estimates.

Requires a populated runfiles directory, its caller's (`RUNFILES_DIR`) or its
own (as `bazel run` provides); a manifest-only launch (such as
`--enable_runfiles=no`) is not supported for any of Ledare's Python programs
because `rules_python`'s launcher requires a runfiles directory.
""",
    attrs = {
        "pdk": attr.label(
            mandatory = True,
            providers = [PdkInfo],
            doc = "The `ledare_pdk` target to bind the renderer to.",
        ),
        "_render": attr.label(
            default = Label("//ledare/view/layout:render"),
            executable = True,
            cfg = "target",
        ),
    },
)

def _pdk_test_catalog_impl(ctx):
    lines = []
    list_lines = []
    runfiles_files = []
    for name, target in sorted(ctx.attr.pdks.items()):
        info = target[PdkInfo]
        if name != info.name:
            fail("%s: pdks key %r does not match %s's pdk_name %r" % (
                ctx.label,
                name,
                target.label,
                info.name,
            ))
        lines.append("manifests {")
        lines.append("  key: " + _textproto_str(name))
        lines.append("  value: " + _textproto_str(rlocationpath(ctx, info.runfiles_manifest)))
        lines.append("}")
        list_lines.append("manifests {")
        list_lines.append("  key: " + _textproto_str(name))
        list_lines.append("  value: " + _textproto_str(rlocationpath(ctx, info.list)))
        list_lines.append("}")
        runfiles_files.append(info.runfiles_manifest)
        runfiles_files.append(info.descriptor)
        runfiles_files.append(info.list)
    txtpb = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    ctx.actions.write(txtpb, "\n".join(lines) + ("\n" if lines else ""))
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    binary_proto_action(
        ctx,
        src = txtpb,
        out = out,
        message = "ledare.PdkCatalog",
        descriptor_sets = ctx.attr._manifest_proto[ProtoInfo].transitive_descriptor_sets,
    )
    lists_txtpb = ctx.actions.declare_file(ctx.label.name + "_lists.txtpb")
    ctx.actions.write(lists_txtpb, "\n".join(list_lines) + ("\n" if list_lines else ""))
    lists_out = ctx.actions.declare_file(ctx.label.name + "_lists.binpb")
    binary_proto_action(
        ctx,
        src = lists_txtpb,
        out = lists_out,
        message = "ledare.PdkCatalog",
        descriptor_sets = ctx.attr._manifest_proto[ProtoInfo].transitive_descriptor_sets,
    )
    return [
        DefaultInfo(
            files = depset([out, lists_out]),
            runfiles = ctx.runfiles(files = [out, lists_out] + runfiles_files),
        ),
    ]

pdk_test_catalog = rule(
    implementation = _pdk_test_catalog_impl,
    doc = "Compiles a test-only `ledare.PdkCatalog` mapping PDK short names to their `runfiles_manifest` rlocationpaths.",
    attrs = {
        "pdks": attr.string_keyed_label_dict(
            mandatory = True,
            providers = [PdkInfo],
            doc = "Map from PDK short name to `ledare_pdk` target.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_manifest_proto": attr.label(
            default = "//ledare/pdk:manifest_proto",
            providers = [ProtoInfo],
        ),
    },
)
