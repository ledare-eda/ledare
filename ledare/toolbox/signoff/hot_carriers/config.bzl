# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compiles and fills a PDK's hot carrier check configuration (`ledare.HotCarriersConfig`)."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkCheckConfigInfo", "PdkEstimateInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

def _hot_carriers_config_impl(ctx):
    estimates = sorted(
        [target[PdkEstimateInfo] for target in ctx.attr.estimates],
        key = lambda est: est.name,
    )
    seen = {}
    for est in estimates:
        if est.fills != "signoff":
            fail("%s: estimate %r fills %r, not \"signoff\"" % (ctx.label, est.name, est.fills))
        if est.answers != "hot_carriers":
            fail("%s: estimate %r answers %r, not \"hot_carriers\"" % (ctx.label, est.name, est.answers))
        if est.name in seen:
            fail("%s: estimates lists %r more than once (%s and %s)" % (
                ctx.label,
                est.name,
                seen[est.name].label,
                est.label,
            ))
        seen[est.name] = est
    own = ctx.file.src
    if own.extension == "txtpb":
        compiled = ctx.actions.declare_file(ctx.label.name + "_own.binpb")
        binary_proto_action(
            ctx,
            src = own,
            out = compiled,
            message = "ledare.HotCarriers",
            descriptor_sets = ctx.attr._signoff_proto[ProtoInfo].transitive_descriptor_sets,
        )
        own = compiled
    estimate_files = [est.file for est in estimates]
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    single_cpu_action(
        ctx,
        runner = ctx.attr._filler[DefaultInfo].files_to_run,
        args = [
            "--hot-carriers=" + own.path,
            "--out=" + out.path,
        ] + ["--estimate=" + f.path for f in estimate_files],
        inputs = [own] + estimate_files,
        outputs = [out],
        mnemonic = "LedareHotCarriersConfig",
        progress_message = "Filling the hot carrier check's configuration for %{label}",
    )
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        OutputGroupInfo(own = depset([own])),
        PdkCheckConfigInfo(
            estimates = estimates,
            hazards = ["hot_carriers"],
        ),
    ]

hot_carriers_config = rule(
    implementation = _hot_carriers_config_impl,
    doc = """Compiles a PDK's `ledare.HotCarriers` textproto (or `.binpb`) and
fills what it leaves unchecked from the listed `ledare_estimate` targets,
writing a compiled `ledare.HotCarriersConfig` binary proto, `<name>.binpb`,
for `hot_carriers_tool`, so that a PDK package outside Ledare needs none of
Ledare's internal schema targets. The output group `own` holds the PDK's own
file compiled.""",
    attrs = {
        "estimates": attr.label_list(
            providers = [PdkEstimateInfo],
            doc = "The PDK package's `ledare_estimate` targets that fill the hazard's figures where the PDK leaves them unchecked; each fills `\"signoff\"` and answers `hot_carriers`.",
        ),
        "src": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's own `ledare.HotCarriers` textproto or binary proto.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_filler": attr.label(
            default = Label("//ledare/toolbox/signoff/hot_carriers:fill_hot_carriers"),
            executable = True,
            cfg = "exec",
        ),
        "_signoff_proto": attr.label(
            default = Label("//ledare/pdk:signoff_proto"),
            providers = [ProtoInfo],
        ),
    },
)
