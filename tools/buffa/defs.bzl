"""buffa's Rust for a proto_library (decisions/pdks_and_tools.md, "Ledare's
Rust reads and writes protobuf with buffa, ...")."""

load("@protobuf//bazel/common:proto_info.bzl", "ProtoInfo")
load("@rules_rust//rust:defs.bzl", "rust_library")

def _buffa_rust_source_impl(ctx):
    info = ctx.attr.proto[ProtoInfo]
    out = ctx.actions.declare_file(ctx.label.name + ".rs")
    args = ctx.actions.args()
    args.add(out, format = "--out=%s")
    args.add(info.direct_descriptor_set, format = "--descriptor_set=%s")
    ctx.actions.run(
        executable = ctx.executable._codegen,
        arguments = [args],
        inputs = [info.direct_descriptor_set],
        outputs = [out],
        mnemonic = "BuffaCodegen",
        progress_message = "Generating buffa's Rust for %{label}",
    )
    return [DefaultInfo(files = depset([out]))]

# The crate's one source, which //tools/buffa:codegen writes from the
# proto_library's own descriptor set.
_buffa_rust_source = rule(
    implementation = _buffa_rust_source_impl,
    attrs = {
        "proto": attr.label(mandatory = True, providers = [ProtoInfo]),
        "_codegen": attr.label(
            default = "//tools/buffa:codegen",
            executable = True,
            cfg = "exec",
        ),
    },
)

def buffa_rust_library(name, proto, crate_name = None, tags = [], visibility = None, **kwargs):
    """A rust_library of buffa's code for a proto_library's own files.

    Each proto package is a module of the crate, nested by the package's parts:
    package `ledare` is `<crate>::ledare`. The proto_library imports no other's
    files: the generator refuses one that does.

    Args:
      name: the rust_library's name.
      proto: the proto_library.
      crate_name: the crate's name, `name` by default.
      tags: the tags of both targets.
      visibility: the rust_library's visibility.
      **kwargs: the common attributes of both targets, such as `testonly`.
    """
    _buffa_rust_source(
        name = name + "_rs",
        proto = proto,
        tags = tags,
        visibility = ["//visibility:private"],
        **kwargs
    )
    rust_library(
        name = name,
        srcs = [":" + name + "_rs"],
        crate_name = crate_name,
        # The generated code is buffa's, which neither Clippy nor rustfmt
        # holds to the repository's style.
        tags = tags + ["noclippy", "norustfmt"],
        visibility = visibility,
        deps = ["@crates//:buffa"],
        **kwargs
    )
