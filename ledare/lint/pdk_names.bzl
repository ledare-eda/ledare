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

load("//ledare:pdk.bzl", "PdkInfo")

# The tag of a block's code, which may name a PDK, as a block whose
# layout differs between PDKs does (ledare_block, ledare/ledare.bzl).
BLOCK_CODE = "block-code"

_KINDS = ("py_library", "py_binary")

def _in_ledare(label):
    return not label.workspace_root and (
        label.package == "ledare" or label.package.startswith("ledare/")
    )

def _pdk_packages(ctx):
    if not ctx.files._descriptors:
        return []
    packages = {}
    flag_label = ctx.attr._descriptors.label
    if flag_label.package and not flag_label.workspace_root:
        packages[flag_label.package] = True
    for file in ctx.files._descriptors:
        if file.owner and file.owner.package and not file.owner.workspace_root:
            packages[file.owner.package] = True
    return sorted(packages.keys())

def _in_packages(label, packages):
    if label.workspace_root:
        return False
    for pkg in packages:
        if label.package == pkg or label.package.startswith(pkg + "/"):
            return True
    return False

def _attribute_targets(value):
    if type(value) == "Target":
        return [value]
    if type(value) == "list":
        return [item for item in value if type(item) == "Target"]
    if type(value) == "dict":
        return [item for item in value.keys() + value.values() if type(item) == "Target"]
    return []

def _pdk_names_impl(target, ctx):
    checked = [
        dep[OutputGroupInfo].pdk_names
        for dep in getattr(ctx.rule.attr, "deps", [])
        if OutputGroupInfo in dep and hasattr(dep[OutputGroupInfo], "pdk_names")
    ]
    rule = ctx.rule
    exempt = (
        not _in_ledare(target.label) or
        rule.attr.testonly or
        rule.kind.endswith("_test") or
        BLOCK_CODE in rule.attr.tags
    )
    pdk_packages = _pdk_packages(ctx)
    if not exempt:
        for attribute in dir(rule.attr):
            for dep in _attribute_targets(getattr(rule.attr, attribute)):
                if PdkInfo in dep or _in_packages(dep.label, pdk_packages):
                    fail("%s depends on %s, in a PDK package; only testonly targets of ledare may depend on a PDK package" % (
                        target.label,
                        dep.label,
                    ))
    if not ctx.files._descriptors or exempt:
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
    args.add_all(pdk_packages, format_each = "--package=%s")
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
