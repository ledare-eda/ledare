# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only rule bundling each PDK's extraction and LVS tool configs for `magic_testing`."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk.bzl", "PdkInfo")
load("//ledare:runfiles.bzl", "rlocationpath")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility(["//ledare/layout"])

def _textproto_str(value):
    escaped = value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
    return '"' + escaped + '"'

def _single_config(ctx, pdk_name, tool_kind, tool):
    if tool == None:
        fail("%s: PDK %r has no `%s` layout tool" % (ctx.label, pdk_name, tool_kind))
    configs = tool.config.to_list()
    if len(configs) != 1:
        fail("%s: PDK %r `%s` tool expected 1 config file, got %d" % (
            ctx.label,
            pdk_name,
            tool_kind,
            len(configs),
        ))
    return configs[0]

def _pdk_magic_configs_impl(ctx):
    extraction_lines = []
    lvs_lines = []
    runfiles_files = []
    for name, target in sorted(ctx.attr.pdks.items()):
        info = target[PdkInfo]
        if name != info.name:
            fail("%s: pdks key %r does not match %s's pdk_name %r" % (
                ctx.label,
                name,
                target.label,
                info.name,
            ))
        ext_cfg = _single_config(ctx, name, "extraction", info.extraction)
        lvs_cfg = _single_config(ctx, name, "lvs", info.lvs)
        extraction_lines.extend([
            "manifests {",
            "  key: " + _textproto_str(name),
            "  value: " + _textproto_str(rlocationpath(ctx, ext_cfg)),
            "}",
        ])
        lvs_lines.extend([
            "manifests {",
            "  key: " + _textproto_str(name),
            "  value: " + _textproto_str(rlocationpath(ctx, lvs_cfg)),
            "}",
        ])
        runfiles_files.extend([ext_cfg, lvs_cfg])

    ext_txtpb = ctx.actions.declare_file(ctx.label.name + "_extraction.txtpb")
    ctx.actions.write(ext_txtpb, "\n".join(extraction_lines) + ("\n" if extraction_lines else ""))
    ext_out = ctx.actions.declare_file(ctx.label.name + "_extraction.binpb")
    binary_proto_action(
        ctx,
        src = ext_txtpb,
        out = ext_out,
        message = "ledare.PdkCatalog",
        descriptor_sets = ctx.attr._manifest_proto[ProtoInfo].transitive_descriptor_sets,
    )

    lvs_txtpb = ctx.actions.declare_file(ctx.label.name + "_lvs.txtpb")
    ctx.actions.write(lvs_txtpb, "\n".join(lvs_lines) + ("\n" if lvs_lines else ""))
    lvs_out = ctx.actions.declare_file(ctx.label.name + "_lvs.binpb")
    binary_proto_action(
        ctx,
        src = lvs_txtpb,
        out = lvs_out,
        message = "ledare.PdkCatalog",
        descriptor_sets = ctx.attr._manifest_proto[ProtoInfo].transitive_descriptor_sets,
    )

    return [
        DefaultInfo(
            files = depset([ext_out, lvs_out]),
            runfiles = ctx.runfiles(files = [ext_out, lvs_out] + runfiles_files),
        ),
    ]

pdk_magic_configs = rule(
    implementation = _pdk_magic_configs_impl,
    doc = "Compiles test-only `ledare.PdkCatalog` maps of each PDK's extraction and LVS tool config rlocationpaths for `magic_testing`.",
    attrs = {
        "pdks": attr.string_keyed_label_dict(
            mandatory = True,
            providers = [PdkInfo],
            doc = "Map from PDK short name to `ledare_pdk` target.",
        ),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
        "_manifest_proto": attr.label(
            default = "//ledare/pdk:manifest_proto",
            providers = [ProtoInfo],
        ),
    },
)
