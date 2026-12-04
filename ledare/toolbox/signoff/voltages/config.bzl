# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compiles and fills a PDK's voltage check configuration (`ledare.VoltagesConfig`)."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkEstimateInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

def _voltages_config_impl(ctx):
    own = ctx.file.src
    if own.extension == "txtpb":
        compiled = ctx.actions.declare_file(ctx.label.name + "_own.binpb")
        binary_proto_action(
            ctx,
            src = own,
            out = compiled,
            message = "ledare.Voltages",
            descriptor_sets = ctx.attr._pdk_proto[ProtoInfo].transitive_descriptor_sets,
        )
        own = compiled
    estimates = sorted(
        [target[PdkEstimateInfo] for target in ctx.attr.estimates],
        key = lambda est: est.name,
    )
    estimate_files = [est.file for est in estimates]
    out = ctx.actions.declare_file(ctx.attr.out or (ctx.label.name + ".binpb"))
    single_cpu_action(
        ctx,
        runner = ctx.attr._filler[DefaultInfo].files_to_run,
        args = [
            "--pdk=" + ctx.attr.pdk,
            "--voltages=" + own.path,
            "--out=" + out.path,
        ] + ["--estimate=" + f.path for f in estimate_files],
        inputs = [own] + estimate_files,
        outputs = [out],
        mnemonic = "LedareVoltagesConfig",
        progress_message = "Filling the voltage check's configuration for %{label}",
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

voltages_config = rule(
    implementation = _voltages_config_impl,
    doc = """Compiles a PDK's `ledare.Voltages` textproto (or `.binpb`) and fills
its unchecked figures from the listed `ledare_estimate` targets, writing a
compiled `ledare.VoltagesConfig` binary proto for `voltages_tool` and
`diode_bias_tool`.""",
    attrs = {
        "estimates": attr.label_list(
            providers = [PdkEstimateInfo],
            doc = "The PDK package's `ledare_estimate` targets that fill unchecked voltage figures.",
        ),
        "out": attr.string(
            doc = "Output `.binpb` filename (defaults to `<name>.binpb`).",
        ),
        "pdk": attr.string(
            mandatory = True,
            doc = "Short name of the PDK (used in diagnostics).",
        ),
        "src": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's own `ledare.Voltages` textproto or binary proto.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_filler": attr.label(
            default = Label("//ledare/toolbox/signoff/voltages:fill_voltages"),
            executable = True,
            cfg = "exec",
        ),
        "_pdk_proto": attr.label(
            default = Label("//ledare/pdk:pdk_proto"),
            providers = [ProtoInfo],
        ),
    },
)
