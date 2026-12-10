# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The `quantity_dimensions` aspect: every `ledare.Quantity` field of every
proto of the repository states its dimension, `(ledare.dimension)`, one
that quantity.py takes, so that no quantity's dimension is left unstated by
omission (decisions/specs.md, "Every Quantity field of every proto states
its dimension, ...").

.bazelrc applies it to every build, as it does `pdk_names`, and asks for
its output group, `quantity_dimensions`, so that `bazel test //...`, which
builds every proto_library, fails on a field without one; it follows every
attribute through which a rule reaches a proto (`_FOLLOWED`: a
py_proto_library's `deps`, a buffa_rust_library's `srcs` and then `proto`,
a test's `data`), so that building any target checks the protos that it
depends on. Of each target of the main repository that has a ProtoInfo,
one action, quantity_dimensions.py, reads the descriptor set of its own
files, which the target writes anyway. `every_proto` checks every .proto
file of the repository besides, that of a `manual` target and that of none
too, and any other in the directories that it scans, so that no proto is
left unchecked by the targets that `//...` builds.
A field that a fixture leaves without a dimension on purpose is exempt only
where `_EXEMPT` names it, and an exemption of a field that states its
dimension fails as one that doesn't.
"""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")

# The fields that may state no dimension, or one that the registry doesn't
# read, by their proto_library's package and name: quantity_test.proto's,
# which show that quantity.py's checks refuse such a field.
_EXEMPT = {
    ("ledare/quantity", "quantity_test_proto"): [
        "ledare.quantity_test.Undeclared.load",
        "ledare.quantity_test.UnreadDimension.power",
    ],
}

# The attributes through which a rule reaches a proto_library: a
# py_proto_library's and a proto_library's `deps`; a buffa_rust_library's
# rust_library's `srcs`, its generated source's rule, and that rule's
# `proto`; and `data`.
_FOLLOWED = ["data", "deps", "proto", "srcs"]

def _targets(value):
    """The targets of an attribute's value: a list, a dict or one."""
    if value == None:
        return []
    if type(value) == "list":
        return value
    if type(value) == "dict":
        return [item for pair in value.items() for item in pair if type(item) == "Target"]
    return [value] if type(value) == "Target" else []

def _quantity_dimensions_impl(target, ctx):
    checked = [
        dep[OutputGroupInfo].quantity_dimensions
        for name in _FOLLOWED
        for dep in _targets(getattr(ctx.rule.attr, name, None))
        if type(dep) == "Target" and OutputGroupInfo in dep and hasattr(dep[OutputGroupInfo], "quantity_dimensions")
    ]
    if ProtoInfo not in target or target.label.workspace_root:
        return [OutputGroupInfo(quantity_dimensions = depset(transitive = checked))]
    descriptor_set = target[ProtoInfo].direct_descriptor_set
    output = ctx.actions.declare_file(ctx.rule.attr.name + ".quantity_dimensions")
    args = ctx.actions.args()
    args.add(descriptor_set, format = "--descriptor-set=%s")
    args.add(output, format = "--out=%s")
    args.add_all(
        _EXEMPT.get((target.label.package, target.label.name), []),
        format_each = "--exempt=%s",
    )
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = [descriptor_set],
        outputs = [output],
        mnemonic = "QuantityDimensions",
        progress_message = "Checking the dimensions of %{label}'s quantities",
    )
    return [OutputGroupInfo(quantity_dimensions = depset([output], transitive = checked))]

quantity_dimensions = aspect(
    implementation = _quantity_dimensions_impl,
    attr_aspects = _FOLLOWED,
    attrs = {
        "_checker": attr.label(
            default = "//ledare/lint:quantity_dimensions_tool",
            cfg = "exec",
            executable = True,
        ),
    },
)

def _every_proto_impl(ctx):
    output = ctx.actions.declare_file(ctx.label.name + ".quantity_dimensions")
    well_known = ctx.files._well_known
    roots = {
        file.path[:file.path.index("/google/protobuf/")]: None
        for file in well_known
    }
    if ctx.files.srcs:
        roots[ctx.files.srcs[0].owner.workspace_root] = None
    args = ctx.actions.args()
    args.add(ctx.executable._protoc, format = "--protoc=%s")
    args.add_all(roots.keys(), format_each = "--import-root=%s")
    args.add(output, format = "--out=%s")
    args.add_all(
        [name for names in _EXEMPT.values() for name in names],
        format_each = "--exempt=%s",
    )
    args.add_all(ctx.files.srcs)
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = ctx.files.srcs + well_known,
        tools = [ctx.executable._protoc],
        outputs = [output],
        mnemonic = "QuantityDimensionsOfEveryProto",
        progress_message = "Checking the dimensions of every proto's quantities",
    )
    return [DefaultInfo(files = depset([output]))]

# Every .proto file of `srcs`, the source tree's (@proto_sources: the
# checked-in files and any other in the directories that it scans), each
# compiled on its own by protoc, as two of them may define one name, their
# imports from the source tree and from the pinned protobuf's descriptor.proto
# and well-known types, and checked as the aspect checks a proto_library's,
# with every exemption.
every_proto = rule(
    implementation = _every_proto_impl,
    attrs = {
        "srcs": attr.label_list(allow_files = [".proto"]),
        "_checker": attr.label(
            default = "//ledare/lint:quantity_dimensions_tool",
            cfg = "exec",
            executable = True,
        ),
        "_protoc": attr.label(
            default = "@protobuf//:protoc",
            cfg = "exec",
            executable = True,
        ),
        "_well_known": attr.label_list(
            default = [
                "@protobuf//:descriptor_proto_srcs",
                "@protobuf//:well_known_type_protos",
            ],
            allow_files = [".proto"],
        ),
    },
)
