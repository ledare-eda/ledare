# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""buffa's Rust for a proto_library (decisions/pdks_and_tools.md, "Ledare's
Rust reads and writes protobuf with buffa, ...")."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("@rules_rust//rust:defs.bzl", "rust_library")
load("//ledare:language_versions.bzl", "RUST_EDITION")

# What a buffa_rust_library's crate holds, for the crates of the protos that
# import its files: the crate's name and the descriptor set of the files that
# it generates.
_BuffaInfo = provider(
    doc = "A buffa_rust_library's crate and the proto files that it holds.",
    fields = {
        "crate_name": "The crate's name.",
        "descriptor_set": "The proto_library's own descriptor set.",
    },
)

def _buffa_rust_source_impl(ctx):
    info = ctx.attr.proto[ProtoInfo]
    out = ctx.actions.declare_file(ctx.label.name + ".rs")
    externs = [dep[_BuffaInfo] for dep in ctx.attr.deps]
    args = ctx.actions.args()
    args.add(out, format = "--out=%s")
    args.add(info.direct_descriptor_set, format = "--descriptor_set=%s")
    args.add_all(info.transitive_descriptor_sets, format_each = "--imports=%s")
    for extern in externs:
        args.add("--extern=%s=%s" % (extern.crate_name, extern.descriptor_set.path))
    if ctx.attr.ordered_maps:
        args.add("--ordered_maps")
    ctx.actions.run(
        executable = ctx.executable._codegen,
        arguments = [args],
        inputs = depset(
            [info.direct_descriptor_set] + [extern.descriptor_set for extern in externs],
            transitive = [info.transitive_descriptor_sets],
        ),
        outputs = [out],
        mnemonic = "BuffaCodegen",
        progress_message = "Generating buffa's Rust for %{label}",
    )
    return [
        DefaultInfo(files = depset([out])),
        _BuffaInfo(
            crate_name = ctx.attr.crate_name,
            descriptor_set = info.direct_descriptor_set,
        ),
    ]

# The crate's one source, which //tools/buffa:codegen writes from the
# proto_library's own descriptor set, with the files that it imports and the
# crates that hold them.
_buffa_rust_source = rule(
    implementation = _buffa_rust_source_impl,
    attrs = {
        "crate_name": attr.string(mandatory = True),
        "deps": attr.label_list(providers = [_BuffaInfo]),
        # Whether its maps are BTreeMaps, which encode in their keys' order.
        "ordered_maps": attr.bool(),
        "proto": attr.label(mandatory = True, providers = [ProtoInfo]),
        "_codegen": attr.label(
            default = "//tools/buffa:codegen",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _source(label):
    """The source target of the buffa_rust_library `label`."""
    label = native.package_relative_label(label)
    return label.same_package_label(label.name + "_rs")

def buffa_rust_library(name, proto, deps = [], crate_name = None, ordered_maps = False, tags = [], visibility = None, **kwargs):
    """A rust_library of buffa's code for a proto_library's own files.

    Each proto package is a module of the crate, nested by the package's parts:
    package `ledare` is `<crate>::ledare`. The types of the files that the
    proto_library imports are the crates' of `deps`, which name them by their
    own modules: a field of type `ledare.Length` from //ledare:units_proto
    is `units_rust_proto::ledare::Length`, though the importing file is of
    package `ledare` too. A file that the proto_library imports is held by a
    crate of `deps`, or is google/protobuf/descriptor.proto, whose types are
    buffa-descriptor's, which no code of the crate may name: the generator
    refuses any other. It also refuses a nested type that an importing crate
    would name otherwise than its own crate does.

    Args:
      name: the rust_library's name.
      proto: the proto_library.
      deps: the buffa_rust_library targets of the proto_libraries whose files
        `proto`'s import.
      crate_name: the crate's name, `name` by default.
      ordered_maps: whether its `map` fields are BTreeMaps, which encode
        their entries in their keys' order, so that a message's bytes are
        the same in every run, rather than buffa's default HashMaps, whose
        order is random: of a crate whose messages a program writes as a
        Bazel action's output.
      tags: the tags of both targets.
      visibility: the visibility of both targets, as the source's is what
        the crates of `deps` read.
      **kwargs: the common attributes of both targets, such as `testonly`.
    """
    crate = crate_name or name.replace("-", "_")
    _buffa_rust_source(
        name = name + "_rs",
        proto = proto,
        crate_name = crate,
        deps = [_source(dep) for dep in deps],
        ordered_maps = ordered_maps,
        tags = tags,
        visibility = visibility,
        **kwargs
    )
    rust_library(
        edition = RUST_EDITION,
        name = name,
        srcs = [":" + name + "_rs"],
        crate_name = crate,
        # The generated code is buffa's, which neither Clippy nor rustfmt
        # holds to the repository's style.
        tags = tags + ["noclippy", "norustfmt"],
        visibility = visibility,
        # Not buffa-descriptor, which holds descriptor.proto's types: a file
        # may import descriptor.proto, as for custom options
        # (ledare/parameters.proto), but the generator refuses code that
        # names its types.
        deps = deps + ["@crates//:buffa"],
        **kwargs
    )
