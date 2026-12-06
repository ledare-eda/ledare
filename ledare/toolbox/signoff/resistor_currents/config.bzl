# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compiles and fills a PDK's resistor current check configuration (`ledare.ResistorCurrents`)."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkCheckConfigInfo", "PdkEstimateInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

_HAZARDS = [
    "resistor_currents",
    "preferred_resistor_currents",
]

def _intermediate_file(ctx, stem):
    """Declares an intermediate `.binpb` in `_<name>/`, which `out` may not use."""
    return ctx.actions.declare_file("_%s/%s.binpb" % (ctx.label.name, stem))

def _check_out(ctx):
    """Refuses an `out` that is `_<name>` or lies in that directory.

    The rule's intermediates are there. The attribute's own package-relative
    path is compared, so the check holds in another module too.
    """
    reserved = "_" + ctx.label.name
    if ctx.attr.out == reserved or ctx.attr.out.startswith(reserved + "/"):
        fail("%s: `out` %r is in %r, which holds the rule's intermediate files; name another" % (
            ctx.label,
            ctx.attr.out,
            reserved + "/",
        ))

def _resistor_currents_config_impl(ctx):
    hazard = ctx.attr.hazard
    estimates = sorted(
        [target[PdkEstimateInfo] for target in ctx.attr.estimates],
        key = lambda est: est.name,
    )
    seen = {}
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
        if est.name in seen:
            fail("%s: estimates lists %r more than once (%s and %s)" % (
                ctx.label,
                est.name,
                seen[est.name].label,
                est.label,
            ))
        seen[est.name] = est

    _check_out(ctx)
    out = ctx.actions.declare_file(ctx.attr.out or (ctx.label.name + ".binpb"))

    own = ctx.file.src
    if own.extension == "txtpb":
        compiled = _intermediate_file(ctx, "own")
        binary_proto_action(
            ctx,
            src = own,
            out = compiled,
            message = "ledare.ResistorCurrents",
            descriptor_sets = ctx.attr._signoff_proto[ProtoInfo].transitive_descriptor_sets,
        )
        own = compiled

    estimate_files = [est.file for est in estimates]
    single_cpu_action(
        ctx,
        runner = ctx.attr._filler[DefaultInfo].files_to_run,
        args = [
            "--hazard=" + hazard,
            "--resistor-currents=" + own.path,
            "--out=" + out.path,
        ] + ["--estimate=" + f.path for f in estimate_files],
        inputs = [own] + estimate_files,
        outputs = [out],
        mnemonic = "LedareResistorCurrentsConfig",
        progress_message = "Filling the %s configuration for %%{label}" % hazard.replace("_", " "),
    )
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        OutputGroupInfo(own = depset([own])),
        PdkCheckConfigInfo(
            estimates = estimates,
            hazards = [hazard],
        ),
    ]

resistor_currents_config = rule(
    implementation = _resistor_currents_config_impl,
    doc = """Compiles a PDK's `ledare.ResistorCurrents` textproto (or `.binpb`)
and fills it from the listed `ledare_estimate` targets for `hazard`
(`"resistor_currents"` or `"preferred_resistor_currents"`), writing a compiled
`ledare.ResistorCurrents` binary proto for `resistor_currents_tool` or
`preferred_resistor_currents_tool` so a PDK package outside Ledare needs none
of Ledare's internal schema targets.""",
    attrs = {
        "estimates": attr.label_list(
            providers = [PdkEstimateInfo],
            doc = "The PDK package's `ledare_estimate` targets that fill this hazard when the PDK leaves it unchecked.",
        ),
        "hazard": attr.string(
            default = "resistor_currents",
            values = _HAZARDS,
            doc = "Which `ledare.HazardAnswers` hazard this configuration answers: `\"resistor_currents\"` (default) or `\"preferred_resistor_currents\"`.",
        ),
        "out": attr.string(
            doc = "Output `.binpb` filename (defaults to `<name>.binpb`).",
        ),
        "src": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's own `ledare.ResistorCurrents` textproto or binary proto.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_filler": attr.label(
            default = Label("//ledare/toolbox/signoff/resistor_currents:fill_resistor_currents"),
            executable = True,
            cfg = "exec",
        ),
        "_signoff_proto": attr.label(
            default = Label("//ledare/pdk:signoff_proto"),
            providers = [ProtoInfo],
        ),
    },
)
