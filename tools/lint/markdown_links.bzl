# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check local Markdown links in the repository's lint output group."""

def _markdown_links_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add("--out", report)
    if ctx.attr.enforce_ledare_public_docs:
        args.add("--enforce-ledare-public-docs")
    if ctx.files.srcs:
        args.add("--source-root", ctx.files.srcs[0].owner.workspace_root)
    for path in ctx.attr.paths:
        args.add("--path", path)
    args.add_all(ctx.files.srcs)
    args.use_param_file("@%s", use_always = True)
    args.set_param_file_format("multiline")
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = ctx.files.srcs,
        outputs = [report],
        mnemonic = "MarkdownLinks",
        progress_message = "Checking local Markdown links and anchors",
    )
    return [
        DefaultInfo(files = depset([report])),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

markdown_links = rule(
    implementation = _markdown_links_impl,
    attrs = {
        "enforce_ledare_public_docs": attr.bool(default = False),
        "paths": attr.string_list(mandatory = True),
        "srcs": attr.label_list(allow_files = [".md"]),
        "_checker": attr.label(
            default = "//tools/lint:markdown_links_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)
