# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Framework rule and provider for a PDK's circuit simulator.

A PDK declares its simulator with `ledare_simulator` (or through the toolbox
macro in `//ledare/toolbox/ngspice:defs.bzl`) and attaches it to
`ledare_pdk(simulator = ...)`.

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
        "compile": "DefaultInfo.files_to_run of the deck compiler executable (in exec configuration).",
        "config": "Compiled `ledare.Simulation` `.binpb` File, the simulator's configuration (ledare/pdk/simulation.proto), or None.",
        "estimates": "Sorted list of `PdkEstimateInfo` providers (`fills` in `\"mismatch\"`, `\"stress\"`) declared on `ledare_simulator.estimates`, ordered by estimate name.",
        "facts": "Compiled `ledare.SimulatorFacts` `.binpb` File, what Ledare's planning reads of the simulator (ledare/pdk/simulator_facts.proto), or None.",
        "kind": "Closed simulator kind: `\"ngspice\"`.",
        "label": "Canonical Label of the `ledare_simulator` target.",
        "merge": "DefaultInfo.files_to_run of the stage merge executable (in exec configuration).",
        "mismatch_models": "Directory File of the mismatch copy of the PDK's models, or None.",
        "mismatch_models_label": "Canonical Label of the `mismatch_models` target, or None.",
        "models": "Directory File of the ordinary copy of the PDK's models, or None.",
        "models_label": "Canonical Label of the `models` target, or None.",
        "solve": "DefaultInfo.files_to_run of the solver executable (in exec configuration).",
        "spice_card_format": "The PDK's compiled cards' facts `.binpb` File, how its devices are written as SPICE cards, which the simulator shares with the PDK's extraction and LVS tools and `ledare_pdk` holds them to, or None of a simulator whose configuration states them itself.",
    },
)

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

def _ledare_simulator_impl(ctx):
    kind = ctx.attr.kind
    if kind == "ngspice":
        if ctx.attr.models == None:
            fail("%s: kind \"ngspice\" requires `models`" % ctx.label)
        if ctx.attr.mismatch_models == None:
            fail("%s: kind \"ngspice\" requires `mismatch_models`" % ctx.label)
        if ctx.attr.cell_devices == None:
            fail("%s: kind \"ngspice\" requires `cell_devices`" % ctx.label)
        if ctx.attr.config == None:
            fail("%s: kind \"ngspice\" requires `config`, its `ledare.Simulation`" % ctx.label)
        if ctx.attr.facts == None:
            fail("%s: kind \"ngspice\" requires `facts`, its `ledare.SimulatorFacts`" % ctx.label)

    cell_devices = _compile_or_keep(
        ctx,
        ctx.file.cell_devices,
        ctx.label.name + "_cell_devices.binpb",
        "ledare.CellDevices",
        ctx.attr._cell_devices_proto,
    )
    config = _compile_or_keep(
        ctx,
        ctx.file.config,
        ctx.label.name + "_simulation.binpb",
        "ledare.Simulation",
        ctx.attr._simulation_proto,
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
    # of none is a simulator whose configuration states them itself, as
    # `ngspice_simulator` gives one.
    cards = ctx.attr.spice_card_format[DefaultInfo].files.to_list() if ctx.attr.spice_card_format != None else []
    if len(cards) > 1 or [f for f in cards if f.extension != "binpb"]:
        fail("%s: `spice_card_format` gives %s, where a simulator takes one compiled file of its cards' facts (`.binpb`), or none" % (
            ctx.label,
            [f.short_path for f in cards],
        ))
    spice_card_format = cards[0] if cards else None

    default_files = (
        [f for f in (cell_devices, config, facts, ctx.file.models, ctx.file.mismatch_models) if f != None] +
        estimate_files
    )

    return [
        DefaultInfo(files = depset(default_files)),
        PdkSimulatorInfo(
            cell_devices = cell_devices,
            compile = ctx.attr.compile[DefaultInfo].files_to_run,
            config = config,
            estimates = estimates,
            facts = facts,
            kind = kind,
            label = ctx.label,
            merge = ctx.attr.merge[DefaultInfo].files_to_run,
            mismatch_models = ctx.file.mismatch_models,
            mismatch_models_label = ctx.attr.mismatch_models.label if ctx.attr.mismatch_models != None else None,
            models = ctx.file.models,
            models_label = ctx.attr.models.label if ctx.attr.models != None else None,
            solve = ctx.attr.solve[DefaultInfo].files_to_run,
            spice_card_format = spice_card_format,
        ),
    ]

ledare_simulator = rule(
    implementation = _ledare_simulator_impl,
    doc = """Declares a configured PDK simulator returning `PdkSimulatorInfo`.

The interface is closed by `kind` (`ngspice`), carrying the simulator's compile,
merge and solve executables (in exec configuration), ordinary and mismatch model
sets (`models` and `mismatch_models`), compiled cell devices (`cell_devices`),
its configuration (`config`, a `ledare.Simulation`, which the descriptor held
until step 4 of proposals/pdk_packages.md), what Ledare's planning reads of it
(`facts`, a `ledare.SimulatorFacts`, which the simulator's package writes of
its configuration, as `ngspice_simulator` does), the cards' facts that it
shares with the PDK's extraction and LVS tools (`spice_card_format`), and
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
            doc = "Deck compiler executable (in exec configuration).",
        ),
        "config": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            doc = "The simulator's configuration (`ledare.Simulation`, ledare/pdk/simulation.proto), `.txtpb` or `.binpb` (required for `kind = \"ngspice\"`).",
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
        "merge": attr.label(
            mandatory = True,
            executable = True,
            cfg = "exec",
            doc = "Stage merge executable (in exec configuration).",
        ),
        "mismatch_models": attr.label(
            allow_single_file = True,
            doc = "Directory of the mismatch copy of the PDK's models (required for `kind = \"ngspice\"`).",
        ),
        "models": attr.label(
            allow_single_file = True,
            doc = "Directory of the ordinary copy of the PDK's models (required for `kind = \"ngspice\"`).",
        ),
        "solve": attr.label(
            mandatory = True,
            executable = True,
            cfg = "exec",
            doc = "Solver executable (in exec configuration).",
        ),
        "spice_card_format": attr.label(
            doc = "The PDK's compiled cards' facts (`<pdk>_spice_card_format.binpb`), how its devices are written as SPICE cards, which the simulator's configuration is filled from and the PDK's extraction and LVS tools take too, the one file (`ledare_pdk` refuses two); none, or a target of no files, of a simulator whose configuration states them itself, which `ledare_pdk` refuses beside layout tools that take a file of them.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_cell_devices_proto": attr.label(
            default = "//ledare/pdk:cell_devices_proto",
            providers = [ProtoInfo],
        ),
        "_simulation_proto": attr.label(
            default = "//ledare/pdk:simulation_proto",
            providers = [ProtoInfo],
        ),
        "_simulator_facts_proto": attr.label(
            default = "//ledare/pdk:simulator_facts_proto",
            providers = [ProtoInfo],
        ),
    },
)
