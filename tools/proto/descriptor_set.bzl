# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A proto_library's descriptor set, with its imports': what a program that
reads messages by their descriptors compiles in or is given, such as a stick
diagram's Schema (proposals/done/stick.md, "The functions") and the
children's libraries' key (ledare/layout/model/library_key.rs)."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")

def _descriptor_set_impl(ctx):
    sets = depset(transitive = [dep[ProtoInfo].transitive_descriptor_sets for dep in ctx.attr.deps])
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    args = ctx.actions.args()
    args.add(out)
    args.add_all(sets)

    # A FileDescriptorSet's files are a repeated field, so the sets' bytes
    # written one after another are the set of all their files.
    ctx.actions.run_shell(
        command = 'out="$1"; shift; cat "$@" > "$out"',
        arguments = [args],
        inputs = sets,
        outputs = [out],
        mnemonic = "DescriptorSet",
        progress_message = "Writing the descriptor set of %{label}",
    )
    return [DefaultInfo(files = depset([out]))]

descriptor_set = rule(
    implementation = _descriptor_set_impl,
    doc = "`<name>.binpb`: the FileDescriptorSet of `deps`' files and of every file that they import.",
    attrs = {
        "deps": attr.label_list(mandatory = True, providers = [ProtoInfo]),
    },
)
