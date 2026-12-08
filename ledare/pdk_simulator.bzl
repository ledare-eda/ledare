# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Framework rule and provider for a PDK's circuit simulator.

A PDK declares its simulator with `ledare_simulator` (or through the toolbox
macro in `//ledare/toolbox/ngspice:defs.bzl`) and attaches it to
`ledare_pdk(simulator = ...)`.

A simulator is two programs (proposals/done/pdk_packages.md, "Step 6 in
detail"): its compile program, which a pool's round runs once a stage
(`LedareCompile`, ledare/spec/simulation.bzl) on the stage's simulations,
and its solve program, which a solver action runs on each session's
request; and its sets of models, each a name and a directory, in the
simulator's order, each of which a session simulates with.

Re-exported from `//ledare:pdk.bzl` so a PDK package needs one framework `load`.
"""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkEstimateInfo")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

SIMULATOR_KINDS = ["ngspice"]

PdkSimulatorInfo = provider(
    doc = "A configured circuit simulator (`kind = \"ngspice\"`) returned by `ledare_simulator`.",
    fields = {
        "cell_devices": "Compiled `ledare.CellDevices` `.binpb` File for the PDK's subcircuit cell devices, or None.",
        "compile": "DefaultInfo.files_to_run of the compile program (in exec configuration), which a pool's round runs once a stage (`LedareCompile`).",
        "compile_files": """The compile program's own files, a list of (flag,
File) pairs, each given to it as `<flag>=<path>` and each an input of its
action, in order, after the PDK's descriptor (`--descriptor`), which every
compile program is given: those that the simulator names its own
(`ledare_simulator.compile_files`), of the ngspice simulator its
configuration (`--simulation`) and its cards' facts
(`--spice-card-format`), which no framework code reads; then its cell
devices (`--cell-devices`), its facts (`--facts`) and each of its
estimates' files, by name (`--estimate`).""",
        "estimates": "Sorted list of `PdkEstimateInfo` providers (`fills` in `\"mismatch\"`, `\"stress\"`) declared on `ledare_simulator.estimates`, ordered by estimate name.",
        "facts": "Compiled `ledare.SimulatorFacts` `.binpb` File, what Ledare's planning reads of the simulator (ledare/pdk/simulator_facts.proto), or None.",
        "kind": "Closed simulator kind: `\"ngspice\"`.",
        "label": "Canonical Label of the `ledare_simulator` target.",
        "model_sets": """The simulator's sets of models, in its order, each a
`struct(name, models, models_label)`: the set's name, lower-case letters and
digits beginning with a letter; the Directory File of its models; and the
canonical Label of the target that gives them. The ngspice simulator's are
`ordinary`, the PDK's own models, and `mismatch`, the copy that deals each
device's mismatch.""",
        "solve": "DefaultInfo.files_to_run of the solve program (in exec configuration), which a solver action runs on one session's request.",
        "spice_card_format": "The PDK's compiled cards' facts `.binpb` File, how its devices are written as SPICE cards, which the simulator shares with the PDK's extraction and LVS tools and `ledare_pdk` holds them to, or None of a simulator that takes none.",
    },
)

_SET_FIRST = "abcdefghijklmnopqrstuvwxyz"
_SET_CHARS = _SET_FIRST + "0123456789"

def valid_set_name(name):
    """Whether `name` may name a simulator's set of models.

    It enters paths, `<pool>/<set>_requests_<n>`, and arguments,
    `--results=<set>=<directory>`, so it is lower-case letters and digits,
    beginning with a letter (proposals/done/pdk_packages.md, "The map of model
    sets").

    Args:
      name: The name.

    Returns:
      Whether it may.
    """
    return bool(name) and name[0] in _SET_FIRST and all([c in _SET_CHARS for c in name.elems()])

def _compile_or_keep(ctx, src, out_name, message, proto_target):
    if src == None:
        return None
    if src.extension == "txtpb":
        out = ctx.actions.declare_file(out_name)
        binary_proto_action(
            ctx,
            src = src,
            out = out,
            message = message,
            descriptor_sets = proto_target[ProtoInfo].transitive_descriptor_sets,
        )
        return out
    return src

def _canonical_label(label):
    return label

def _sets(ctx):
    """The simulator's sets of models, in the order given, each checked."""
    if not ctx.attr.model_sets:
        fail("%s: a simulator has at least one set of models (`model_sets`)" % ctx.label)
    found = []
    for name, target in ctx.attr.model_sets.items():
        if not valid_set_name(name):
            fail("%s: the set of models %r isn't named by lower-case letters and digits beginning with a letter" % (ctx.label, name))
        files = target[DefaultInfo].files.to_list()
        if len(files) != 1:
            fail("%s: the set of models %r (%s) gives %d files, where a set is one directory of models" % (ctx.label, name, target.label, len(files)))
        if not files[0].is_directory:
            fail("%s: the set of models %r (%s) gives the file %s, where a set is one directory of models" % (ctx.label, name, target.label, files[0].short_path))
        found.append(struct(name = name, models = files[0], models_label = _canonical_label(target.label)))
    return found

def _own_compile_files(ctx):
    """The compile program's own files that the simulator names, each a (flag, File) pair, in the order given.

    Args:
      ctx: The rule's context.

    Returns:
      The pairs; refused where a flag isn't `--<name>`, or a target gives
      other than one file.
    """
    found = []
    for flag, target in ctx.attr.compile_files.items():
        if not flag.startswith("--") or len(flag) < 3 or "=" in flag:
            fail("%s: the compile program's file %s isn't named by a flag, `--<name>`" % (ctx.label, flag))
        files = target[DefaultInfo].files.to_list()
        if len(files) != 1:
            fail("%s: the compile program's file %s (%s) gives %d files, where it is one" % (ctx.label, flag, target.label, len(files)))
        found.append((flag, files[0]))
    return found

def _ledare_simulator_impl(ctx):
    kind = ctx.attr.kind
    if kind == "ngspice":
        if ctx.attr.cell_devices == None:
            fail("%s: kind \"ngspice\" requires `cell_devices`" % ctx.label)
        if ctx.attr.facts == None:
            fail("%s: kind \"ngspice\" requires `facts`, its `ledare.SimulatorFacts`" % ctx.label)
    sets = _sets(ctx)

    cell_devices = _compile_or_keep(
        ctx,
        ctx.file.cell_devices,
        ctx.label.name + "_cell_devices.binpb",
        "ledare.CellDevices",
        ctx.attr._cell_devices_proto,
    )
    facts = _compile_or_keep(
        ctx,
        ctx.file.facts,
        ctx.label.name + "_simulator_facts.binpb",
        "ledare.SimulatorFacts",
        ctx.attr._simulator_facts_proto,
    )

    estimates_by_name = {}
    for target in ctx.attr.estimates:
        est = target[PdkEstimateInfo]
        if est.fills not in ("mismatch", "stress"):
            fail("%s: simulator estimate %r (%s) fills %r; simulator estimates must fill \"mismatch\" or \"stress\"" % (
                ctx.label,
                est.name,
                est.label,
                est.fills,
            ))
        if est.name in estimates_by_name:
            fail("%s: estimates lists %r more than once (%s and %s)" % (
                ctx.label,
                est.name,
                estimates_by_name[est.name].label,
                est.label,
            ))
        estimates_by_name[est.name] = est
    estimates = [estimates_by_name[name] for name in sorted(estimates_by_name)]
    estimate_files = (
        [est.file for est in estimates] +
        [est.coefficients for est in estimates if est.coefficients != None]
    )

    # The cards' facts that the simulator shares, at most one file: a target
    # of none is a simulator that takes none.
    cards = ctx.attr.spice_card_format[DefaultInfo].files.to_list() if ctx.attr.spice_card_format != None else []
    if len(cards) > 1 or [f for f in cards if f.extension != "binpb"]:
        fail("%s: `spice_card_format` gives %s, where a simulator takes one compiled file of its cards' facts (`.binpb`), or none" % (
            ctx.label,
            [f.short_path for f in cards],
        ))
    spice_card_format = cards[0] if cards else None

    # The compile program's own files, in the order that it is given them:
    # those that the simulator names its own, in the order given, the ngspice
    # simulator's configuration and its cards' facts; then its cell devices,
    # its facts, and each estimate's part, a mismatch's read part and a
    # stress's coefficients, by name
    # (ledare/toolbox/ngspice/compile/batch_main.rs).
    own = _own_compile_files(ctx)
    compile_files = own + [
        (flag, found)
        for flag, found in (("--cell-devices", cell_devices), ("--facts", facts))
        if found != None
    ] + [
        ("--estimate", est.coefficients if est.fills == "stress" else est.file)
        for est in estimates
    ]

    default_files = (
        [f for _, f in own] +
        [f for f in (cell_devices, facts) if f != None] +
        [found.models for found in sets] +
        estimate_files
    )

    # Its runfiles carry its files and its two programs, so that a test that
    # simulates in process, given the simulator as data, finds what the PDK's
    # manifest names (`PdkManifest.compile_program`, ledare/sim/kernel.py).
    compile = ctx.attr.compile[DefaultInfo]
    solve = ctx.attr.solve[DefaultInfo]
    runfiles = ctx.runfiles(
        files = default_files + [compile.files_to_run.executable, solve.files_to_run.executable],
    ).merge_all([compile.default_runfiles, solve.default_runfiles])

    return [
        DefaultInfo(files = depset(default_files), runfiles = runfiles),
        PdkSimulatorInfo(
            cell_devices = cell_devices,
            compile = ctx.attr.compile[DefaultInfo].files_to_run,
            compile_files = compile_files,
            estimates = estimates,
            facts = facts,
            kind = kind,
            label = ctx.label,
            model_sets = sets,
            solve = ctx.attr.solve[DefaultInfo].files_to_run,
            spice_card_format = spice_card_format,
        ),
    ]

ledare_simulator = rule(
    implementation = _ledare_simulator_impl,
    doc = """Declares a configured PDK simulator returning `PdkSimulatorInfo`.

The interface is closed by `kind` (`ngspice`), carrying the simulator's two
programs (in exec configuration), its compile program (`compile`), which a
pool's round runs once a stage, and its solve program (`solve`), which a
solver action runs on each session; its sets of models (`model_sets`), each by its
name, in the simulator's order; its compile program's own files
(`compile_files`), of the ngspice simulator its configuration and its cards'
facts, its own formats, which no framework code reads; its compiled cell
devices (`cell_devices`); what Ledare's planning reads of it (`facts`, a
`ledare.SimulatorFacts`, which the simulator's package writes of its
configuration, as `ngspice_simulator` does); the cards' facts that it shares
with the PDK's extraction and LVS tools (`spice_card_format`); and
mismatch/stress `ledare_estimate` targets (`estimates`).
""",
    attrs = {
        "cell_devices": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            doc = "The PDK's subcircuit cell devices (`ledare.CellDevices`), `.txtpb` or `.binpb` (required for `kind = \"ngspice\"`).",
        ),
        "compile": attr.label(
            mandatory = True,
            executable = True,
            cfg = "exec",
            doc = "The compile program (in exec configuration), which a pool's round runs once a stage on the stage's simulations (`LedareCompile`).",
        ),
        "compile_files": attr.string_keyed_label_dict(
            allow_files = True,
            doc = "The compile program's own files, each by the flag that it is given as, `<flag>=<path>`, in the order given, each one file, before the cell devices', the facts' and the estimates' that the rule gives it: of `ngspice_simulator`, `--simulation`, its configuration, and `--spice-card-format`, its cards' facts, the simulator's own formats, which no framework code reads.",
        ),
        "estimates": attr.label_list(
            providers = [PdkEstimateInfo],
            doc = "The PDK's mismatch and stress `ledare_estimate` targets (`fills` in `\"mismatch\"`, `\"stress\"`).",
        ),
        "facts": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            doc = "What Ledare's planning reads of the simulator (`ledare.SimulatorFacts`, ledare/pdk/simulator_facts.proto), `.txtpb` or `.binpb`, which the simulator's package writes of its configuration, as `ngspice_simulator` does (required for `kind = \"ngspice\"`).",
        ),
        "kind": attr.string(
            mandatory = True,
            values = SIMULATOR_KINDS,
            doc = "Closed simulator kind: `ngspice`.",
        ),
        "model_sets": attr.string_keyed_label_dict(
            allow_files = True,
            mandatory = True,
            doc = "The simulator's sets of models, each by its name, lower-case letters and digits beginning with a letter, to the directory of its models, in the simulator's order, which a reader's list of a pool's results follows: of `ngspice_simulator`, `ordinary`, the PDK's own models, and `mismatch`, the copy that deals each device's mismatch. A set that a simulator adds later comes after its others.",
        ),
        "solve": attr.label(
            mandatory = True,
            executable = True,
            cfg = "exec",
            doc = "The solve program (in exec configuration), which a solver action runs on one session's request.",
        ),
        "spice_card_format": attr.label(
            doc = "The PDK's compiled cards' facts (`<pdk>_spice_card_format.binpb`), how its devices are written as SPICE cards, which the simulator shares with the PDK's extraction and LVS tools, the one file (`ledare_pdk` refuses two), and which `ngspice_simulator` gives its compile program too (`compile_files`, `--spice-card-format`); none, or a target of no files, of a simulator that takes none, which `ledare_pdk` refuses beside layout tools that take a file of them.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_cell_devices_proto": attr.label(
            default = "//ledare/pdk:cell_devices_proto",
            providers = [ProtoInfo],
        ),
        "_simulator_facts_proto": attr.label(
            default = "//ledare/pdk:simulator_facts_proto",
            providers = [ProtoInfo],
        ),
    },
)
