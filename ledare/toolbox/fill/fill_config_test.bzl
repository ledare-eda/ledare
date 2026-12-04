# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper rules for fill configuration tests."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("//ledare:pdk.bzl", "PdkInfo")
load("//tools/proto:binary_proto.bzl", "BINARY_PROTO_COMPILER", "binary_proto_action")

visibility(["//ledare/toolbox/fill:__pkg__"])

def _pdk_fill_tool_config_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    fill_tool = pdk_info.fill
    if fill_tool == None:
        fail("%s: PDK %s (%s) names no fill layout tool" % (ctx.label, pdk_info.name, pdk_info.label))
    config_files = fill_tool.config.to_list()
    if len(config_files) != 1:
        fail("%s: fill layout tool %s must declare exactly one config file (got %d)" % (
            ctx.label,
            fill_tool.label,
            len(config_files),
        ))
    config = config_files[0]
    return [
        DefaultInfo(
            files = depset([config]),
            runfiles = ctx.runfiles(files = [config], transitive_files = fill_tool.files),
        ),
    ]

pdk_fill_tool_config = rule(
    implementation = _pdk_fill_tool_config_impl,
    attrs = {
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Exposes the single FillConfig file selected by `pdk[PdkInfo].fill.config`, with `fill.files` in runfiles.",
)

def _doc_textproto_binpb_impl(ctx):
    extracted = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    binpb = ctx.actions.declare_file(ctx.label.name + ".binpb")
    ctx.actions.run_shell(
        inputs = [ctx.file.doc],
        outputs = [extracted],
        arguments = [ctx.attr.message, ctx.file.doc.path, extracted.path],
        command = """
set -euo pipefail
awk -v msg="$1" '
/^```textproto[[:space:]]*$/ { in_block = 1; buf = ""; next }
in_block && /^```[[:space:]]*$/ {
    in_block = 0
    if (index(buf, "# proto-message: " msg) > 0) {
        found++
        out = buf
    }
    next
}
in_block { buf = buf $0 "\\n" }
END {
    if (found != 1) {
        printf("expected 1 textproto block for %s in %s, found %d\\n", msg, FILENAME, found) > "/dev/stderr"
        exit 1
    }
    printf "%s", out
}
' "$2" > "$3"
""",
        mnemonic = "ExtractDocTextproto",
        progress_message = "Extracting %s example from %%{input}" % ctx.attr.message,
    )
    binary_proto_action(
        ctx,
        src = extracted,
        out = binpb,
        message = ctx.attr.message,
        descriptor_sets = ctx.attr.proto[ProtoInfo].transitive_descriptor_sets,
    )
    return [
        DefaultInfo(
            files = depset([binpb]),
            runfiles = ctx.runfiles(files = [binpb]),
        ),
    ]

doc_textproto_binpb = rule(
    implementation = _doc_textproto_binpb_impl,
    attrs = {
        "doc": attr.label(allow_single_file = [".md"], mandatory = True),
        "message": attr.string(mandatory = True),
        "proto": attr.label(mandatory = True, providers = [ProtoInfo]),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
    },
    doc = "Extracts the fenced textproto block naming `message` from `doc` and compiles it with `binary_proto`.",
)
