# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check every repository textproto in the project's lint output group."""

def _textproto_headers_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add("--out", report)
    if ctx.files.srcs:
        args.add("--source-root", ctx.files.srcs[0].root.path)
    args.add_all(ctx.files.srcs)
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = ctx.files.srcs,
        outputs = [report],
        mnemonic = "TextprotoHeaders",
        progress_message = "Checking textproto headers",
    )
    return [
        DefaultInfo(files = depset([report])),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

textproto_headers = rule(
    implementation = _textproto_headers_impl,
    attrs = {
        "srcs": attr.label_list(allow_files = [".txtpb"]),
        "_checker": attr.label(
            default = "//third_party/lint:textproto_headers_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)
