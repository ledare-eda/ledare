# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compiles a PDK's electromigration check configuration (`ledare.Electromigration`)."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkCheckConfigInfo")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

def _electromigration_config_impl(ctx):
    own = ctx.file.src
    if own.extension == "txtpb":
        compiled = ctx.actions.declare_file(ctx.label.name + ".binpb")
        binary_proto_action(
            ctx,
            src = own,
            out = compiled,
            message = "ledare.Electromigration",
            descriptor_sets = ctx.attr._pdk_proto[ProtoInfo].transitive_descriptor_sets,
        )
        own = compiled
    return [
        DefaultInfo(files = depset([own]), runfiles = ctx.runfiles(files = [own])),
        PdkCheckConfigInfo(
            estimates = [],
            hazards = ["electromigration"],
        ),
    ]

electromigration_config = rule(
    implementation = _electromigration_config_impl,
    doc = """Compiles a PDK's `ledare.Electromigration` textproto (or passes a
`.binpb` through): its limits, a copy of its descriptor's
`signoff.electromigration`, for `electromigration_tool`'s `config`, so that a
PDK package outside Ledare needs none of Ledare's internal schema targets.
Unlike the other checks' configurations it isn't filled here: the tool fills
it for each block (`fill_electromigration`), from the estimates that the
electromigration pool's planning reads, as the block takes them, and then
from the tool's own `estimates`.""",
    attrs = {
        "src": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's own `ledare.Electromigration` textproto or binary proto.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_pdk_proto": attr.label(
            default = Label("//ledare/pdk:pdk_proto"),
            providers = [ProtoInfo],
        ),
    },
)
