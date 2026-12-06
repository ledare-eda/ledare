# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What Ledare's planning reads of the ngspice simulator, of its
configuration: the rule that `ngspice_simulator` (defs.bzl) declares beside
the simulator."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare/toolbox/ngspice/config:config.bzl", "NgspiceConfigInfo")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("//ledare/toolbox/ngspice/...")

def _ngspice_simulator_facts_impl(ctx):
    # A configuration that `ngspice_config` filled from the PDK's cards'
    # facts is the simulator's of those cards' facts, which its layout tools
    # take too.
    if NgspiceConfigInfo in ctx.attr.config and ctx.file.spice_cards != None:
        filled = ctx.attr.config[NgspiceConfigInfo].spice_cards
        if filled != ctx.file.spice_cards:
            fail("%s: the configuration %s is filled from %s, not the simulator's `spice_cards`, %s" % (
                ctx.label,
                ctx.file.config.short_path,
                filled.short_path,
                ctx.file.spice_cards.short_path,
            ))
    simulation = ctx.file.config
    if simulation.extension == "txtpb":
        compiled = ctx.actions.declare_file(ctx.label.name + "_simulation.binpb")
        binary_proto_action(
            ctx,
            src = simulation,
            out = compiled,
            message = "ledare.Simulation",
            descriptor_sets = ctx.attr._simulation_proto[ProtoInfo].transitive_descriptor_sets,
        )
        simulation = compiled
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [
            "--simulation=" + simulation.path,
            "--facts=" + out.path,
        ],
        inputs = [simulation],
        outputs = [out],
        mnemonic = "LedareSimulatorFacts",
        progress_message = "Writing what Ledare's planning reads of %{label}",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# `<name>.binpb`, the `ledare.SimulatorFacts` of `config`, the ngspice
# simulator's configuration (`ledare.Simulation`, `.txtpb` or `.binpb`):
# its samples a session, its corners, its added mismatch and its cells
# whose mismatch the models draw, add or restore, so that each is stated
# once, in the configuration (decisions/pdks_and_tools.md, "What Ledare's
# planning reads of a simulator is `SimulatorFacts`, ...").
ngspice_simulator_facts = rule(
    implementation = _ngspice_simulator_facts_impl,
    attrs = {
        "config": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
        ),
        # The simulator's cards' facts, which a configuration that
        # `ngspice_config` filled must have been filled from.
        "spice_cards": attr.label(allow_single_file = [".binpb"]),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_simulation_proto": attr.label(
            default = "//ledare/pdk:simulation_proto",
            providers = [ProtoInfo],
        ),
        "_tool": attr.label(
            default = "//ledare/toolbox/ngspice/facts:simulator_facts",
            executable = True,
            cfg = "exec",
        ),
    },
)
