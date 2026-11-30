# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Compile a textproto to deterministic binary bytes before expensive actions."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")

# The attribute of the compiler, binary_proto.cc, for a rule that runs
# `binary_proto_action`, under the name `_binary_proto_compiler`.
BINARY_PROTO_COMPILER = attr.label(
    default = Label("//tools/proto:binary_proto"),
    executable = True,
    cfg = "exec",
)

def binary_proto_action(ctx, src, out, message, descriptor_sets, allow_partial = False, allow_extensions = False):
    """Compiles `src`, a textproto of `message`, to `out`, its binary bytes.

    The action of the rule `binary_proto`, for a rule that derives the
    message or its descriptors, as a block's requirements' are. The rule
    runs the compiler of its `_binary_proto_compiler`
    (`BINARY_PROTO_COMPILER`).

    Args:
      ctx: The rule's context.
      src: The File of the textproto.
      out: The File of the binary serialization, declared.
      message: The message's full proto name.
      descriptor_sets: A depset of FileDescriptorSet Files that hold the
        message's file and every file that it imports, each once at least.
      allow_partial: If True, accept messages missing required fields (for
        partial overlay textprotos such as a variant's or parent block's raw
        input file). Defaults to False.
      allow_extensions: If True, accept protobuf extensions (for block
        parameter/requirement textprotos that use extensions, while keeping all
        strict checks active inside them). Defaults to False.
    """
    arguments = ctx.actions.args()
    arguments.add("--message=" + message)
    arguments.add("--source=" + src.short_path)
    if allow_partial:
        arguments.add("--allow_partial")
    if allow_extensions:
        arguments.add("--allow_extensions")
    arguments.add_all(descriptor_sets, format_each = "--descriptor_set=%s")
    arguments.add(src)
    arguments.add(out)
    ctx.actions.run(
        executable = ctx.executable._binary_proto_compiler,
        arguments = [arguments],
        inputs = depset([src], transitive = [descriptor_sets]),
        outputs = [out],
        mnemonic = "BinaryProto",
        progress_message = "Compiling %{input}",
    )

def _binary_proto_impl(ctx):
    out = ctx.actions.declare_file(ctx.attr.out)
    binary_proto_action(
        ctx,
        src = ctx.file.src,
        out = out,
        message = ctx.attr.message,
        descriptor_sets = ctx.attr.proto[ProtoInfo].transitive_descriptor_sets,
        allow_partial = ctx.attr.allow_partial,
        allow_extensions = ctx.attr.allow_extensions,
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# `src`, a textproto of `message`, a full proto name of `proto`'s files or
# of those that they import, as `out`, its binary serialization, written
# deterministically by the one compiler, binary_proto.cc, on protobuf's own
# text-format parser and the descriptor sets of `proto` and its imports. A
# comment-only edit writes identical bytes and reruns no reader; a file
# that doesn't parse fails here, naming `src` and the line.
binary_proto = rule(
    implementation = _binary_proto_impl,
    attrs = {
        "allow_extensions": attr.bool(default = False),
        "allow_partial": attr.bool(default = False),
        "message": attr.string(mandatory = True),
        "out": attr.string(mandatory = True),
        "proto": attr.label(mandatory = True, providers = [ProtoInfo]),
        "src": attr.label(allow_single_file = [".txtpb"], mandatory = True),
        "_binary_proto_compiler": BINARY_PROTO_COMPILER,
    },
)
