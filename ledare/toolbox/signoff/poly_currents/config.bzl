# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compiles and fills a PDK's poly check configuration (`ledare.PolyCurrentsConfig`)."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkEstimateInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

_HAZARDS = [
    "poly_currents",
    "narrow_poly",
]

def _intermediate_file(ctx, out_rel, stem):
    """Declares an intermediate `.binpb` path that cannot collide with `out`."""
    prefix = "_" + ctx.label.name
    if out_rel == prefix or out_rel == ("%s/%s.binpb" % (prefix, stem)):
        prefix = prefix + "_compiled"
    return ctx.actions.declare_file("%s/%s.binpb" % (prefix, stem))

def _poly_currents_config_impl(ctx):
    hazard = ctx.attr.hazard
    estimates = sorted(
        [target[PdkEstimateInfo] for target in ctx.attr.estimates],
        key = lambda est: est.name,
    )
    for est in estimates:
        if est.fills != "signoff":
            fail("%s: estimate %r fills %r, not \"signoff\"" % (ctx.label, est.name, est.fills))
        if est.answers != hazard:
            hint = " (set `hazard = %r` if this config is for that hazard)" % est.answers if est.answers in _HAZARDS else ""
            fail("%s: estimate %r answers %r, not %r%s" % (
                ctx.label,
                est.name,
                est.answers,
                hazard,
                hint,
            ))

    out = ctx.actions.declare_file(ctx.attr.out or (ctx.label.name + ".binpb"))
    pkg_prefix = ctx.label.package + "/" if ctx.label.package else ""
    out_rel = out.short_path.removeprefix(pkg_prefix)

    own = ctx.file.src
    if own.extension == "txtpb":
        compiled = _intermediate_file(ctx, out_rel, "own")
        binary_proto_action(
            ctx,
            src = own,
            out = compiled,
            message = "ledare.PolyCurrents",
            descriptor_sets = ctx.attr._signoff_proto[ProtoInfo].transitive_descriptor_sets,
        )
        own = compiled

    resistance = ctx.file.poly_resistance
    if resistance.extension == "txtpb":
        compiled = _intermediate_file(ctx, out_rel, "poly_resistance")
        binary_proto_action(
            ctx,
            src = resistance,
            out = compiled,
            message = "ledare.LayerResistance",
            descriptor_sets = ctx.attr._pdk_proto[ProtoInfo].transitive_descriptor_sets,
        )
        resistance = compiled

    estimate_files = [est.file for est in estimates]
    single_cpu_action(
        ctx,
        runner = ctx.attr._filler[DefaultInfo].files_to_run,
        args = [
            "--hazard=" + hazard,
            "--poly-currents=" + own.path,
            "--poly-resistance=" + resistance.path,
            "--out=" + out.path,
        ] + ["--estimate=" + f.path for f in estimate_files],
        inputs = [own, resistance] + estimate_files,
        outputs = [out],
        mnemonic = "LedarePolyCurrentsConfig",
        progress_message = "Filling the %s configuration for %%{label}" % hazard.replace("_", " "),
    )
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        OutputGroupInfo(
            own = depset([own]),
            poly_resistance = depset([resistance]),
        ),
    ]

poly_currents_config = rule(
    implementation = _poly_currents_config_impl,
    doc = """Compiles a PDK's `ledare.PolyCurrents` textproto (or `.binpb`) and
`ledare.LayerResistance` poly resistance textproto (or `.binpb`), fills
unchecked figures from the listed `ledare_estimate` targets for `hazard`
(`"poly_currents"` or `"narrow_poly"`), and writes a compiled
`ledare.PolyCurrentsConfig` binary proto for `poly_currents_tool` or
`narrow_poly_tool` so a PDK package outside Ledare needs none of Ledare's
internal schema targets.""",
    attrs = {
        "estimates": attr.label_list(
            providers = [PdkEstimateInfo],
            doc = "The PDK package's `ledare_estimate` targets that fill this hazard when the PDK leaves it or its figures unchecked.",
        ),
        "hazard": attr.string(
            default = "poly_currents",
            values = _HAZARDS,
            doc = "Which `ledare.Signoff` hazard this configuration answers: `\"poly_currents\"` (default) or `\"narrow_poly\"`.",
        ),
        "out": attr.string(
            doc = "Output `.binpb` filename (defaults to `<name>.binpb`).",
        ),
        "poly_resistance": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's poly sheet resistance (`ledare.LayerResistance`) textproto or binary proto.",
        ),
        "src": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's own `ledare.PolyCurrents` textproto or binary proto.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_filler": attr.label(
            default = Label("//ledare/toolbox/signoff/poly_currents:fill_poly_currents"),
            executable = True,
            cfg = "exec",
        ),
        "_pdk_proto": attr.label(
            default = Label("//ledare/pdk:pdk_proto"),
            providers = [ProtoInfo],
        ),
        "_signoff_proto": attr.label(
            default = Label("//ledare/pdk:signoff_proto"),
            providers = [ProtoInfo],
        ),
    },
)
