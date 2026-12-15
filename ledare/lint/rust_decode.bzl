# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The `rust_decode` aspect: Ledare's Rust decodes every protobuf input
through `//ledare:build_decode_rust`, which reads with no bound of buffa's
own on a message's elements or unknown fields (decisions/pdks_and_tools.md,
"Ledare's Rust decodes every protobuf input ..."). Of each Rust library and
binary of the main repository, one action, rust_decode_main.rs, parses the
sources that the target lists with rust-analyzer's parser and refuses a decode
that uses buffa's defaults, which refused a capacitor array's rows placed and
its lowering's request.

The lint configuration applies it (.bazelrc, `build:lint`), as it does
clippy, to a target's own sources. A `testonly` target, a `rust_test`, a file
of tests and code that `#[cfg(test)]` or `#[test]` marks are exempt, as the
rule is the programs'; `_EXEMPT` names the packages that the rule doesn't
reach.
"""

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

def _exempt(label):
    return any([
        label.package == package or label.package.startswith(package + "/")
        for package in _EXEMPT
    ])

def _rust_decode_impl(target, ctx):
    if (
        target.label.workspace_root or
        ctx.rule.kind not in _KINDS or
        getattr(ctx.rule.attr, "testonly", False) or
        _exempt(target.label)
    ):
        return []
    sources = [
        file
        for file in ctx.rule.files.srcs
        if file.is_source and file.extension == "rs"
    ]
    if not sources:
        return []
    report = ctx.actions.declare_file(ctx.rule.attr.name + ".rust_decode")
    args = ctx.actions.args()
    args.add(report, format = "--out=%s")
    args.add_all(sources)
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = sources,
        outputs = [report],
        mnemonic = "RustDecode",
        progress_message = "Checking that %{label} decodes through build_decode",
    )
    return [OutputGroupInfo(rules_lint_human = depset([report]))]

rust_decode = aspect(
    implementation = _rust_decode_impl,
    attrs = {
        "_checker": attr.label(
            default = "//ledare/lint:rust_decode_tool",
            cfg = "exec",
            executable = True,
        ),
    },
)
