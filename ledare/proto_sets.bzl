# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The descriptor sets of the protos that a target depends on, which the
block macros (ledare.bzl) and `ledare_values` (values.bzl) read a message's
descriptor from, so that no block code runs to read one."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")

visibility(["//ledare/..."])

ProtoSetsInfo = provider(
    doc = "The descriptor sets of the proto_libraries that a library depends on, at any depth.",
    fields = {"sets": "A depset of the Files of their descriptor sets."},
)

def _proto_sets_impl(target, ctx):
    direct = [target[ProtoInfo].transitive_descriptor_sets] if ProtoInfo in target else []
    deps = getattr(ctx.rule.attr, "deps", [])
    found = [dep[ProtoSetsInfo].sets for dep in deps if ProtoSetsInfo in dep] if type(deps) == "list" else []
    return [ProtoSetsInfo(sets = depset(transitive = direct + found))]

# Gathers the descriptor sets of the proto_libraries that a library depends
# on, through each py_proto_library to its proto_library.
proto_sets = aspect(
    implementation = _proto_sets_impl,
    attr_aspects = ["deps"],
)
