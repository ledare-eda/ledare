# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Expose a package's loaded rule metadata to the repository's lint build."""

def _license_check_impl(name, visibility):
    package = native.package_name()
    anchor = "//%s:%s" % (package, name)

    # Anchor the loading-phase query in this package. siblings() reads the
    # fully loaded package, including rules created by any finalizer. The
    # genquery scope is not a configured dependency (even on itself).
    metadata = {}
    if package == "third_party" or package.startswith("third_party/"):
        metadata["package_metadata"] = ["//LICENSES:no_source"]
    native.genquery(
        name = name,
        scope = [anchor],
        expression = "kind(' rule$', siblings(%s))" % repr(anchor),
        opts = [
            "--output=streamed_jsonproto",
            "--noproto:flatten_selects",
            "--noproto:locations",
            "--noproto:include_starlark_rule_env",
            "--noproto:include_synthetic_attribute_hash",
        ],
        tags = ["manual"],
        testonly = True,
        visibility = visibility + ["//third_party/lint:__pkg__"],
        **metadata
    )

license_check = macro(implementation = _license_check_impl)

LicenseLintRootInfo = provider(
    doc = "Marks the repository license lint target.",
    fields = [],
)

def _license_lint_root_impl(_ctx):
    return [LicenseLintRootInfo()]

license_lint_root = rule(
    implementation = _license_lint_root_impl,
    provides = [LicenseLintRootInfo],
)
