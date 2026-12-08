# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The Rust sources of the repository's own that a crate builds from, its
dependencies' too, for mirrored_test.py, which reads them for the copies of
value types' methods that they hold (decisions/layout_library.md, "A value
type's data may be in both languages, ...")."""

_RustSourcesInfo = provider(
    doc = "The repository's own Rust sources of a target and its dependencies.",
    fields = ["files"],
)

def _listed(value):
    if value == None:
        return []
    if type(value) == "list":
        return value
    return [value]

def _aspect_impl(_target, ctx):
    own = [
        f
        for f in getattr(ctx.rule.files, "srcs", [])
        if f.is_source and f.extension == "rs" and not f.owner.workspace_name
    ]
    deps = [
        dep[_RustSourcesInfo].files
        for attr in ("deps", "crate", "program", "binary")
        for dep in _listed(getattr(ctx.rule.attr, attr, None))
        if _RustSourcesInfo in dep
    ]
    return [_RustSourcesInfo(files = depset(own, transitive = deps))]

_rust_sources_aspect = aspect(
    implementation = _aspect_impl,
    attr_aspects = ["deps", "crate", "program", "binary"],
)

def _rust_sources_impl(ctx):
    files = depset(transitive = [dep[_RustSourcesInfo].files for dep in ctx.attr.crates])
    return [DefaultInfo(files = files)]

rust_sources = rule(
    implementation = _rust_sources_impl,
    doc = "The repository's own Rust sources that `crates` build from, theirs and their dependencies'.",
    attrs = {
        "crates": attr.label_list(aspects = [_rust_sources_aspect]),
    },
)
