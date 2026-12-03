# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The `pdk_names` aspect: no Python of Ledare's but its tests' names a PDK
(decisions/pdks_and_tools.md, "Ledare's Python names no PDK, ...").

.bazelrc applies it to every build, as it does ty's (typecheck.bzl), sets
`--//ledare/lint:pdk_descriptors=//pdks:descriptors`, and asks for its output
group, `pdk_names`, so that `bazel test //...` fails on a PDK's name, and it
follows `deps`, so that building a binary checks its libraries. When the flag
is left at its default (`//ledare/lint:no_pdk_descriptors`, empty), the aspect
emits no actions and returns an empty output group, so a downstream module
doesn't depend on any PDK package. Of a target in an ledare package of the
main repository, but one that is `testonly` or a test or that `ledare_block`
tags as a block's code (`BLOCK_CODE`), whose `deps` are still followed: a
`py_library`'s or `py_binary`'s own source files are read by one action,
pdk_names.py, against the PDKs' names and families from their compiled
descriptors (`//ledare/lint:pdk_descriptors`), so that a new PDK needs no
code; a rule of another kind with Python sources fails its analysis, as they
would go unread. A generated file, as a listing that the build writes from
listing.bzl, says what its data says, and isn't read.
"""

# The tag of a block's code, which may name a PDK, as a block whose
# layout differs between PDKs does (ledare_block, ledare/ledare.bzl).
BLOCK_CODE = "block-code"

_KINDS = ("py_library", "py_binary")

def _in_ledare(label):
    return not label.workspace_root and (
        label.package == "ledare" or label.package.startswith("ledare/")
    )

def _pdk_names_impl(target, ctx):
    checked = [
        dep[OutputGroupInfo].pdk_names
        for dep in getattr(ctx.rule.attr, "deps", [])
        if OutputGroupInfo in dep and hasattr(dep[OutputGroupInfo], "pdk_names")
    ]
    if not ctx.files._descriptors:
        return [OutputGroupInfo(pdk_names = depset(transitive = checked))]
    rule = ctx.rule
    if (not _in_ledare(target.label) or rule.attr.testonly or
        rule.kind.endswith("_test") or BLOCK_CODE in rule.attr.tags):
        return [OutputGroupInfo(pdk_names = depset(transitive = checked))]
    sources = [
        src
        for src in getattr(rule.files, "srcs", [])
        if src.is_source and src.extension == "py"
    ]
    if rule.kind not in _KINDS:
        if sources:
            fail("%s, a %s, has Python sources, %s, which the pdk_names aspect reads of %s targets alone; make it one, or testonly" % (
                target.label,
                rule.kind,
                ", ".join([src.short_path for src in sources]),
                " and ".join(_KINDS),
            ))
        return [OutputGroupInfo(pdk_names = depset(transitive = checked))]
    if not sources:
        return [OutputGroupInfo(pdk_names = depset(transitive = checked))]
    output = ctx.actions.declare_file(rule.attr.name + ".pdk_names")
    args = ctx.actions.args()
    args.add_all(ctx.files._descriptors, format_each = "--descriptor=%s")
    args.add(output, format = "--out=%s")
    args.add_all(sources)
    ctx.actions.run(
        executable = ctx.executable._scanner,
        arguments = [args],
        inputs = sources + ctx.files._descriptors,
        outputs = [output],
        mnemonic = "PdkNames",
        progress_message = "Checking %{label} for PDKs' names",
    )
    return [OutputGroupInfo(pdk_names = depset([output], transitive = checked))]

pdk_names = aspect(
    implementation = _pdk_names_impl,
    attr_aspects = ["deps"],
    attrs = {
        "_descriptors": attr.label(
            default = "//ledare/lint:pdk_descriptors",
            allow_files = True,
        ),
        "_scanner": attr.label(
            default = "//ledare/lint:pdk_names_tool",
            cfg = "exec",
            executable = True,
        ),
    },
)
