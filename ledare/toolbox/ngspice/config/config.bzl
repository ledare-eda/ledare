# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The ngspice simulator's compiled configuration, filled from the PDK's
cards' facts, which its layout tools take too, so that each fact is stated
once (decisions/pdks_and_tools.md, "The cards' facts that extraction, LVS and
a SPICE simulator share are a toolbox configuration of their own")."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

NgspiceConfigInfo = provider(
    doc = """An ngspice simulator's compiled configuration, as `ngspice_config`
fills it, with the cards' facts that it was filled from.""",
    fields = {
        "spice_card_format": """The File of the cards' facts, a binary
`ledare.toolbox.spice.CardFormat`, which the simulator's macro holds its
`spice_card_format` to.""",
    },
)

def _ngspice_config_impl(ctx):
    simulation = ctx.file.src
    if simulation.extension == "txtpb":
        compiled = ctx.actions.declare_file(ctx.label.name + "_stated.binpb")
        binary_proto_action(
            ctx,
            src = simulation,
            out = compiled,
            message = "ledare.Simulation",
            descriptor_sets = ctx.attr._simulation_proto[ProtoInfo].transitive_descriptor_sets,
        )
        simulation = compiled
    cards = ctx.file.spice_card_format
    out = ctx.outputs.out
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [
            "--simulation=" + simulation.path,
            "--spice-card-format=" + cards.path,
            "--out=" + out.path,
        ],
        inputs = [simulation, cards],
        outputs = [out],
        mnemonic = "LedareNgspiceConfig",
        progress_message = "Filling %{label} from the PDK's cards' facts",
    )
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        NgspiceConfigInfo(spice_card_format = cards),
    ]

# `out`, the ngspice simulator's compiled configuration (`ledare.Simulation`,
# ledare/pdk/simulation.proto): `src`, the PDK's configuration of its own
# (`.txtpb` or `.binpb`), which states none of the cards' facts, filled from
# `spice_card_format`, the PDK's cards' facts (`ledare.toolbox.spice.CardFormat`,
# compiled), which its layout tools take.
ngspice_config = rule(
    implementation = _ngspice_config_impl,
    attrs = {
        "out": attr.output(mandatory = True),
        "spice_card_format": attr.label(
            allow_single_file = [".binpb"],
            mandatory = True,
        ),
        "src": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_simulation_proto": attr.label(
            default = "//ledare/pdk:simulation_proto",
            providers = [ProtoInfo],
        ),
        "_tool": attr.label(
            default = "//ledare/toolbox/ngspice/config:ngspice_config",
            executable = True,
            cfg = "exec",
        ),
    },
)
