# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Starlark macro for bundling viewer ES modules with esbuild."""

load("@aspect_rules_js//js:defs.bzl", "js_library", "js_run_binary")

def view_js_bundle(name, entry_point, out, srcs, deps = [], visibility = None):
    """Lints `srcs` with ESLint via `js_library` and bundles `entry_point` into `out`.

    Args:
        name: Target name for the generated bundle action.
        entry_point: Label of the entry `.mjs` module in `srcs`.
        out: Generated single-file IIFE filename (distinct from any `js_library` source).
        srcs: All local `.mjs` modules belonging to this viewer.
        deps: Optional `js_library` targets (such as `//ledare/view/common:common_js`).
        visibility: Optional visibility for the bundle target.
    """
    lib_name = name + "_sources"
    js_library(
        name = lib_name,
        srcs = srcs,
        deps = deps,
    )
    js_run_binary(
        name = name,
        srcs = [entry_point, ":" + lib_name] + deps,
        outs = [out],
        args = [
            entry_point,
            "--bundle",
            "--format=iife",
            "--target=es2022",
            "--platform=browser",
            "--legal-comments=none",
            "--outfile=" + out,
        ],
        chdir = native.package_name(),
        tool = Label("//ledare/view:esbuild"),
        visibility = visibility,
    )
