# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compiles a PDK's resistor current check configuration (`ledare.ResistorCurrents`)."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

def _resistor_currents_config_impl(ctx):
    out = ctx.actions.declare_file(ctx.attr.out or (ctx.label.name + ".binpb"))
    binary_proto_action(
        ctx,
        src = ctx.file.src,
        out = out,
        message = "ledare.ResistorCurrents",
        descriptor_sets = ctx.attr._signoff_proto[ProtoInfo].transitive_descriptor_sets,
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

resistor_currents_config = rule(
    implementation = _resistor_currents_config_impl,
    doc = """Compiles a PDK's `ledare.ResistorCurrents` textproto into a binary
proto for `resistor_currents_tool` or `preferred_resistor_currents_tool`, so a
PDK package outside Ledare needs none of Ledare's internal schema targets.""",
    attrs = {
        "out": attr.string(
            doc = "Output `.binpb` filename (defaults to `<name>.binpb`).",
        ),
        "src": attr.label(
            allow_single_file = [".txtpb"],
            mandatory = True,
            doc = "The PDK's `ledare.ResistorCurrents` textproto.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_signoff_proto": attr.label(
            default = Label("//ledare/pdk:signoff_proto"),
            providers = [ProtoInfo],
        ),
    },
)
