# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symbolic macro of a project's own that wraps `ledare_block` and
`ledare_variant`, as a sweep's macro makes variants of a block
(docs/proposals/done/bazel_sweeps.md): what a package outside
`//ledare:internal` can do with the block macros' public API alone."""

load("//ledare:ledare.bzl", "ledare_block", "ledare_variant")

visibility("private")

def _wrapped_block_impl(name, visibility, schematic, parameters_message, pdks, parameters_files, verification, deps):
    ledare_block(
        name = name,
        schematic = schematic,
        parameters_message = parameters_message,
        pdks = pdks,
        parameters_files = parameters_files,
        verification = verification,
        deps = deps,
        visibility = visibility,
    )

    # Its variant, which keeps the block's parameters on each of its
    # processes, named by the block's label, of the BUILD file's package.
    ledare_variant(
        name = name + "_kept",
        block = ":" + name,
        has_layout = False,
        processes = list(parameters_files),
        visibility = visibility,
    )

wrapped_block = macro(
    doc = """A block without a layout, `name`, and its variant, `name_kept`,
which keeps the block's parameters; each with every target that the block
macros make of it.""",
    implementation = _wrapped_block_impl,
    attrs = {
        "deps": attr.label_list(
            doc = "As `ledare_block`'s.",
            configurable = False,
        ),
        "parameters_files": attr.string_keyed_label_dict(
            doc = "As `ledare_block`'s.",
            mandatory = True,
            configurable = False,
        ),
        "parameters_message": attr.string(
            doc = "As `ledare_block`'s.",
            mandatory = True,
            configurable = False,
        ),
        "pdks": attr.string_keyed_label_dict(
            doc = "As `ledare_block`'s.",
            mandatory = True,
            configurable = False,
        ),
        "schematic": attr.label(
            doc = "As `ledare_block`'s.",
            mandatory = True,
            configurable = False,
        ),
        "verification": attr.label(
            doc = "As `ledare_block`'s.",
            mandatory = True,
            configurable = False,
        ),
    },
)
