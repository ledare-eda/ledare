# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The matching invariant's configuration of a PDK, `ledare_matching_config`.

Matching is Ledare's own invariant on every PDK, so its configuration's format
is the framework's (`ledare.MatchingConfig`,
ledare/signoff/matching/matching_config.proto): the PDK's figures of the
check, filled from the PDK package's estimates of `matching`, and poly's
resistance per square, by which the same wiring meshes a net's poly. A PDK
names it on `ledare_pdk`'s `matching`, and the matching report and the
sign-off table read it (`PdkInfo.matching`; proposals/done/pdk_packages.md, "Step
2's toolbox split", "What 2.18 gives a home first"). Re-exported from
`//ledare:pdk.bzl`.
"""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk_checks.bzl", "PdkEstimateInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility("public")

PdkMatchingInfo = provider(
    doc = "A PDK's matching configuration, which `ledare_matching_config` writes.",
    fields = {
        "config": "Compiled `ledare.MatchingConfig` `.binpb` File, its figures filled from the PDK's estimates.",
        "estimates": "The `PdkEstimateInfo` providers of the estimates that fill its figures, in their names' order, which `ledare_pdk` holds to its own by name and label.",
        "label": "The Label of the `ledare_matching_config` target.",
    },
)

def _compiled(ctx, src, stem, message, proto):
    """`src` compiled to `_<name>/<stem>.binpb`, or `src` itself if compiled."""
    if src.extension != "txtpb":
        return src
    out = ctx.actions.declare_file("_%s/%s.binpb" % (ctx.label.name, stem))
    binary_proto_action(
        ctx,
        src = src,
        out = out,
        message = message,
        descriptor_sets = proto[ProtoInfo].transitive_descriptor_sets,
    )
    return out

def _ledare_matching_config_impl(ctx):
    estimates = sorted(
        [target[PdkEstimateInfo] for target in ctx.attr.estimates],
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
        if est.fills != "signoff" or est.answers != "matching":
            fail("%s: estimate %r fills %r of %r, not the figures of `matching`" % (
                ctx.label,
                est.name,
                est.fills,
                est.answers,
            ))
    figures = _compiled(ctx, ctx.file.figures, "figures", "ledare.MatchingFigures", ctx.attr._signoff_proto)
    resistance = None
    if ctx.file.poly_resistance:
        resistance = _compiled(ctx, ctx.file.poly_resistance, "poly_resistance", "ledare.LayerResistance", ctx.attr._pdk_proto)
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    estimate_files = [est.file for est in estimates]
    single_cpu_action(
        ctx,
        runner = ctx.attr._filler[DefaultInfo].files_to_run,
        args = ["--figures=" + figures.path] +
               (["--poly-resistance=" + resistance.path] if resistance else []) +
               ["--estimate=" + f.path for f in estimate_files] +
               ["--out=" + out.path],
        inputs = [figures] + ([resistance] if resistance else []) + estimate_files,
        outputs = [out],
        mnemonic = "LedareMatchingConfig",
        progress_message = "Filling the matching configuration of %{label} from the PDK package's estimates",
    )
    return [
        DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out])),
        # The PDK's own figures, compiled and unfilled.
        OutputGroupInfo(figures = depset([figures])),
        PdkMatchingInfo(
            config = out,
            estimates = estimates,
            label = ctx.label,
        ),
    ]

ledare_matching_config = rule(
    implementation = _ledare_matching_config_impl,
    doc = """Compiles and fills a PDK's matching configuration for `ledare_pdk.matching`.

Writes `<name>.binpb`, a `ledare.MatchingConfig`: the PDK's own matching figures
(`figures`, a `ledare.MatchingFigures` textproto that it compiles, or a
compiled `.binpb`), with each figure that they leave `unchecked` filled from
`estimates`, the PDK package's `ledare_estimate` targets of `matching`, in
their names' order, and the fill's records; and poly's resistance per square
(`poly_resistance`, a `ledare.LayerResistance`), where the PDK gives it, by
which the matching check's same wiring meshes a net's poly. It compiles the
textprotos itself, so that a PDK package outside Ledare needs none of Ledare's
internal schema targets.""",
    attrs = {
        "estimates": attr.label_list(
            providers = [PdkEstimateInfo],
            doc = "The PDK package's `ledare_estimate` targets of `matching` (`fills = \"signoff\"`, `readers = [\"matching\"]`).",
        ),
        "figures": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            mandatory = True,
            doc = "The PDK's own `ledare.MatchingFigures`: the non-minimum size (`sizes`) and the rules that its sources state as guidelines (`guideline_rules`).",
        ),
        "poly_resistance": attr.label(
            allow_single_file = [".txtpb", ".binpb"],
            doc = "Poly's resistance per square (`ledare.LayerResistance`), where the PDK gives it.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_filler": attr.label(
            default = Label("//ledare/signoff/matching:fill_matching"),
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
