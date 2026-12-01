# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check the project template's Bazel version in the lint output group."""

def _project_template_bazelversion_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add(ctx.file.version)
    args.add(ctx.file.template_version)
    args.add(report)
    ctx.actions.run(
        executable = ctx.executable._checker,
        arguments = [args],
        inputs = [ctx.file.version, ctx.file.template_version],
        outputs = [report],
        mnemonic = "ProjectTemplateBazelVersion",
        progress_message = "Checking the project template's Bazel version",
    )
    return [
        DefaultInfo(files = depset([report])),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

project_template_bazelversion = rule(
    implementation = _project_template_bazelversion_impl,
    attrs = {
        "template_version": attr.label(allow_single_file = True, mandatory = True),
        "version": attr.label(allow_single_file = True, mandatory = True),
        "_checker": attr.label(
            default = "//tools/lint:project_template_bazelversion_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)
