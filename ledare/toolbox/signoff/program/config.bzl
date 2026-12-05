# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The sign-off tool's configuration, filled from the PDK package's estimates.

`signoff_tool_config` compiles a PDK's own `SignoffToolConfig`
(ledare/pdk/signoff_tool.proto), its textproto as
`pdks/<pdk>/<pdk>_signoff_tool.txtpb` or a compiled `.binpb`, and fills it with
the PDK package's estimates of its hazards' figures, as answers.py filled the
catalogue's `signoff` set, into the file that the sign-off program reads, the
tool's `config` (proposals/pdk_packages.md, "Step 2's toolbox split", 2.17).
It compiles the textproto itself, as `voltages_config` does, so that a PDK
package outside Ledare needs none of Ledare's internal schema targets."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkCheckConfigInfo", "PdkEstimateInfo")
load("//ledare/pdk:answers.bzl", "ANSWERS_TOOL_ATTR", "SIGNOFF_ANSWERS", "signoff_tool_answers_action")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility(["//ledare/toolbox/signoff"])

SIGNOFF_TOOL_HAZARDS = sorted(SIGNOFF_ANSWERS)

def _signoff_tool_config_impl(ctx):
    own = ctx.file.config
    if own.extension == "txtpb":
        compiled = ctx.actions.declare_file(ctx.label.name + "_own.binpb")
        binary_proto_action(
            ctx,
            src = own,
            out = compiled,
            message = "ledare.SignoffToolConfig",
            descriptor_sets = ctx.attr._signoff_tool_proto[ProtoInfo].transitive_descriptor_sets,
        )
        own = compiled

    # The estimates of the hazards whose estimates filled the catalogue's
    # `signoff` set, which the program read until 2.17, and no other's: the
    # move fills nothing that the set left unfilled, as one of another of the
    # fourteen hazards would fill an answer that the report still lists as
    # unchecked (`SignoffToolConfig.unchecked`).
    estimates = sorted(
        [
            est
            for est in [target[PdkEstimateInfo] for target in ctx.attr.estimates]
            if est.fills == "signoff" and est.answers in SIGNOFF_ANSWERS
        ],
        key = lambda est: est.name,
    )
    seen = {}
    for est in estimates:
        if est.name in seen:
            fail("%s: estimates lists %r more than once (%s and %s)" % (
                ctx.label,
                est.name,
                seen[est.name].label,
                est.label,
            ))
        seen[est.name] = est
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    signoff_tool_answers_action(
        ctx,
        out,
        descriptor = ctx.file.descriptor,
        config = own,
        estimates = [est.file for est in estimates],
    )
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        # The PDK's own configuration, compiled, unfilled.
        OutputGroupInfo(own = depset([own])),
        PdkCheckConfigInfo(
            estimates = estimates,
            hazards = SIGNOFF_TOOL_HAZARDS,
        ),
    ]

signoff_tool_config = rule(
    implementation = _signoff_tool_config_impl,
    doc = """Compiles and fills a PDK's sign-off tool's configuration from its estimates.

Writes `<name>.binpb`, the PDK's own `SignoffToolConfig` (`config`, a textproto
that it compiles, or a compiled `.binpb`) with each figure of its hazards that
it leaves out filled from those of `estimates` that fill one of the hazards
whose estimates filled the catalogue's `signoff` set (`SIGNOFF_ANSWERS` of
ledare/pdk/answers.bzl), in their names' order, and the fill's records
(answers.py's `--signoff-tool`). The output group `own` holds the PDK's own
configuration, compiled and unfilled.""",
    attrs = dict(
        {
            "config": attr.label(
                allow_single_file = [".txtpb", ".binpb"],
                mandatory = True,
                doc = "The PDK's own `SignoffToolConfig`: its textproto, or its compiled `.binpb`.",
            ),
            "descriptor": attr.label(
                allow_single_file = [".binpb"],
                mandatory = True,
                doc = "The PDK's compiled descriptor, which names the PDK whose estimates fill it.",
            ),
            "estimates": attr.label_list(
                providers = [PdkEstimateInfo],
                doc = "The PDK package's `ledare_estimate` targets.",
            ),
            "_binary_proto_compiler": BINARY_PROTO_COMPILER,
            "_signoff_tool_proto": attr.label(
                default = Label("//ledare/pdk:signoff_tool_proto"),
                providers = [ProtoInfo],
            ),
        },
        **ANSWERS_TOOL_ATTR
    ),
)
