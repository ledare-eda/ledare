# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A Python module in Rust, a PyO3 extension that rules_rust_pyo3 builds,
with its stubs for ty (decisions/pdks_and_tools.md, "Ledare's Rust reaches
Python through PyO3 extensions, ...")."""

load("@rules_python//python:py_library.bzl", "py_library")
load("@rules_rust//rust:defs.bzl", "rustfmt_aspect")
load("@rules_rust_pyo3//:defs.bzl", "pyo3_extension")
load("//ledare:language_versions.bzl", "RUST_EDITION")

def _rustfmt_checks_impl(ctx):
    return [OutputGroupInfo(rustfmt_checks = ctx.attr.crate[OutputGroupInfo].rustfmt_checks)]

# The extension's own Rust checked by rustfmt in --config=lint, as clippy
# checks it: rules_rust_pyo3 0.73.0 forwards its rustfmt group misspelt
# ("rusfmt_checks"), and `pyo3_extension` tags the crate `manual`, so lint's
# aspects, which a pattern's targets get, reach it only through this.
_rustfmt_checks = rule(
    implementation = _rustfmt_checks_impl,
    attrs = {"crate": attr.label(aspects = [rustfmt_aspect], mandatory = True)},
)

def _stubs_impl(ctx):
    (stub,) = ctx.attr.extension[OutputGroupInfo].pyo3_type_stubs.to_list()
    if stub.root.path == ctx.bin_dir.path:
        return [DefaultInfo(files = depset([stub]))]
    linked = ctx.actions.declare_file(stub.basename)
    ctx.actions.symlink(output = linked, target_file = stub)
    return [DefaultInfo(files = depset([linked]))]

# The extension's stubs where ty reads them: stubgen's own where the
# extension's configuration is the caller's, as in an optimized build, and
# else a link to them in the caller's output root (opt_stubs_test).
_stubs = rule(
    implementation = _stubs_impl,
    attrs = {"extension": attr.label(mandatory = True)},
)

def pyo3_module(name, module, srcs, deps = [], py_deps = [], visibility = None, **kwargs):
    """A py_library, `name`, of the extension `module` of its package.

    `pyo3_extension` builds `<name>_pyo3`, a shared library of `srcs`
    whose `#[pymodule]` is `module` (`_core` for ledare.layout._core),
    optimized, against the hermetic Python's limited API. Its stubs, which
    rules_rust_pyo3's stubgen writes from the library's introspection data,
    are written in the extension's configuration, optimized; ty finds a
    generated module only in the output root of the configuration that it
    checks (third_party/python/typecheck.bzl), so in another, as a fastbuild
    build's, `<name>_stubs` links them there, and they are the library's
    `pyi_srcs`.

    Args:
        name: The py_library, which a Python target depends on.
        module: The module's name in its package, the `#[pymodule]`'s.
        srcs: The extension's Rust: its module, which converts Python's
            values and calls `deps`, the crates that hold the logic.
        deps: The crates that the extension links.
        py_deps: The Python libraries that the extension imports as it
            runs, which its py_library carries.
        visibility: The py_library's; the rest are the package's own.
        **kwargs: Passed to every target, as `tags`.
    """
    extension = name + "_pyo3"
    pyo3_extension(
        edition = RUST_EDITION,
        name = extension,
        srcs = srcs,
        module_name = module,
        deps = deps,
        stubs = True,
        visibility = ["//visibility:private"],
        **kwargs
    )
    _stubs(
        name = name + "_stubs",
        extension = extension,
        visibility = ["//visibility:private"],
        **kwargs
    )
    _rustfmt_checks(
        name = name + "_rustfmt",
        crate = extension + "_shared",
        visibility = ["//visibility:private"],
        **kwargs
    )
    py_library(
        name = name,
        pyi_srcs = [name + "_stubs"],
        deps = [extension] + py_deps,
        visibility = visibility,
        **kwargs
    )
