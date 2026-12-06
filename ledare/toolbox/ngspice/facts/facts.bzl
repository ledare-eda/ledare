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
    # The simulator's cards' facts: those that `ngspice_config` filled its
    # configuration from, which its layout tools take too, and which a
    # `spice_card_format` given beside it must be; none of a configuration that
    # states them itself, which no file of them may be given beside, as
    # nothing would hold it to them.
    cards = ctx.file.spice_card_format
    if NgspiceConfigInfo in ctx.attr.config:
        filled = ctx.attr.config[NgspiceConfigInfo].spice_card_format
        if cards != None and filled != cards:
            fail("%s: the configuration %s is filled from %s, not the simulator's `spice_card_format`, %s" % (
                ctx.label,
                ctx.file.config.short_path,
                filled.short_path,
                cards.short_path,
            ))
        cards = filled
    elif cards != None:
        fail(("%s: the configuration %s states the cards' facts itself, which nothing holds to the " +
              "simulator's `spice_card_format`, %s; fill it from that file with `ngspice_config`") % (
            ctx.label,
            ctx.file.config.short_path,
            cards.short_path,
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
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        OutputGroupInfo(spice_card_format = depset([cards] if cards != None else [])),
    ]

# `<name>.binpb`, the `ledare.SimulatorFacts` of `config`, the ngspice
# simulator's configuration (`ledare.Simulation`, `.txtpb` or `.binpb`):
# its samples a session, its corners, its added mismatch and its cells
# whose mismatch the models draw, add or restore, so that each is stated
# once, in the configuration (decisions/pdks_and_tools.md, "What Ledare's
# planning reads of a simulator is `SimulatorFacts`, ...").
# Its output group `spice_card_format` holds the simulator's cards' facts, those
# that `ngspice_config` filled `config` from (`spice_card_format`, where given,
# must be that file), or none of a configuration that states them itself.
ngspice_simulator_facts = rule(
    implementation = _ngspice_simulator_facts_impl,
    attrs = {
        "config": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
        ),
        # The simulator's cards' facts, which a configuration that
        # `ngspice_config` filled must have been filled from, and which a
        # configuration that states them itself may not be given.
        "spice_card_format": attr.label(allow_single_file = [".binpb"]),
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
