# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The `rust_decode` aspect: Ledare's Rust decodes every protobuf input
through `//ledare:build_decode_rust`, which reads with no bound of buffa's
own on a message's elements or unknown fields (decisions/pdks_and_tools.md,
"Ledare's Rust decodes every protobuf input ..."). Of each Rust library and
binary of the main repository, one action, rust_decode_main.rs, parses the
files of the crate that a build without tests compiles, from its root, with
rust-analyzer's parser and refuses a decode that uses buffa's defaults, which
refused a capacitor array's rows placed and its lowering's request.

The lint configuration applies it (.bazelrc, `build:lint`), as it does
clippy, to the targets that it builds, and through `_WRAPPED` to the `manual`
crates that a PyO3 extension or a `native_binary` wraps. A `testonly` target,
a `rust_test`, a module declared under `#[cfg(test)]` and code that
`#[cfg(test)]` or `#[test]` marks are exempt, as the rule is the programs';
`_EXEMPT` names the packages that the rule doesn't reach.
"""

load("@rules_rust//rust:defs.bzl", "rust_common")

# The packages that the rule doesn't govern, each with its reason: the code
# generator, an Apache-2.0 package that may not depend on `//ledare`; the
# third-party packages, which keep their own; and `quantity`, which depends on
# no other package of Ledare's and reads only its registry, embedded and of a
# fixed size (decisions/pdks_and_tools.md, the rule's exceptions).
_EXEMPT = [
    "ledare/quantity",
    "third_party",
    "tools",
]

_KINDS = ["rust_binary", "rust_library", "rust_shared_library", "rust_static_library"]

# The attributes by which a target that wraps a Rust crate names it: a PyO3
# extension's `py_pyo3_library` names its `rust_shared_library` (`extension`,
# tools/pyo3/defs.bzl), and a `native_binary` its `rust_binary`
# (third_party/ortools/native.bzl). The crates are `manual`, so that
# `//...` doesn't name them, and the aspect reaches them through these, as it
# applies at the top alone.
_WRAPPED = ["binary", "extension"]

_RustDecodeInfo = provider(
    doc = "The rust_decode reports of a target and of the crates that it wraps.",
    fields = {"reports": "A depset of the reports' files."},
)

def _exempt(label):
    return any([
        label.package == package or label.package.startswith(package + "/")
        for package in _EXEMPT
    ])

def _wrapped_reports(ctx):
    reports = []
    for name in _WRAPPED:
        value = getattr(ctx.rule.attr, name, None)
        if value == None:
            continue
        for dep in (value if type(value) == "list" else [value]):
            if type(dep) == "Target" and _RustDecodeInfo in dep:
                reports.append(dep[_RustDecodeInfo].reports)
    return reports

def _crate_root(target, ctx, sources):
    """The crate's root, as rules_rust finds it, among `sources`."""
    if rust_common.crate_info in target:
        root = target[rust_common.crate_info].root
        if root:
            # A crate with generated sources or compile data has its sources
            # linked into the output tree, the root among them: the file of
            # the source tree that it links is the root to read.
            for file in sources:
                if file.is_source and file.short_path == root.short_path:
                    return file
            return root
    crate_root = getattr(ctx.rule.files, "crate_root", [])
    if crate_root:
        return crate_root[0]
    if len(sources) == 1:
        return sources[0]
    crate_name = getattr(ctx.rule.attr, "crate_name", "") or ctx.rule.attr.name.replace("-", "_")
    default = "main.rs" if ctx.rule.kind == "rust_binary" else "lib.rs"
    for name in [default, crate_name + ".rs", ctx.rule.attr.name + ".rs"]:
        for file in sources:
            if file.basename == name:
                return file
    fail("rust_decode: no crate root of %s among its sources" % target.label)

def _generated_argument(file):
    # Where rustc finds it: rules_rust puts a crate's generated sources
    # beside its others, by their short paths.
    return "--generated=" + file.short_path

def _report(target, ctx):
    """The target's own report, where the rule governs it."""
    if (
        target.label.workspace_root or
        ctx.rule.kind not in _KINDS or
        getattr(ctx.rule.attr, "testonly", False) or
        _exempt(target.label)
    ):
        return None
    sources = [file for file in ctx.rule.files.srcs if file.extension == "rs"]
    if not sources:
        return None
    root = _crate_root(target, ctx, sources)
    if not root.is_source:
        # Generated code, a crate of buffa's code generator's.
        return None
    report = ctx.actions.declare_file(ctx.rule.attr.name + ".rust_decode")
    args = ctx.actions.args()
    args.add(report, format = "--out=%s")
    args.add(root, format = "--root=%s")
    args.add_all(
        [file for file in sources if not file.is_source],
        map_each = _generated_argument,
    )
    read = [file for file in sources if file.is_source]
    args.add_all(read)
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = read + ([root] if root not in read else []),
        outputs = [report],
        mnemonic = "RustDecode",
        progress_message = "Checking that %{label} decodes through build_decode",
    )
    return report

def _rust_decode_impl(target, ctx):
    report = _report(target, ctx)
    wrapped = _wrapped_reports(ctx)
    if report == None and not wrapped:
        return []
    reports = depset([report] if report else [], transitive = wrapped)
    return [_RustDecodeInfo(reports = reports), OutputGroupInfo(rules_lint_human = reports)]

rust_decode = aspect(
    implementation = _rust_decode_impl,
    attr_aspects = _WRAPPED,
    attrs = {
        "_checker": attr.label(
            default = "//ledare/lint:rust_decode_tool",
            cfg = "exec",
            executable = True,
        ),
    },
)
